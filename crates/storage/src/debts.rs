//! Долги (займы) и графики погашений: создание, правка, оплата строк, мягкое удаление
//!.

use jiff::Timestamp;
use jiff::civil::Date;
use planning_budget_core::calc::{debt_is_closed, validate_schedule};
use planning_budget_core::{
    CategoryId, DebtId, DebtPaymentStatus, Money, TxId, TxStatus, YearMonth,
};
use rusqlite::{Connection, Row, params};

use crate::dataset::{payment_status_from_str, payment_status_str};
use crate::records::{
    RecordSource, month_of, parse_date, parse_month, validate_amount, validate_title,
};
use crate::transactions::status_str;
use crate::{Db, StorageError, stamp};

const SELECT_DEBT: &str = "SELECT id, lender, amount, taken_month, taken_date, category_id, \
                           transaction_id, comment, closed_at FROM";

/// Строка графика погашения.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DebtPaymentRecord {
    pub id: i64,
    pub month: YearMonth,
    pub amount: Money,
    pub status: DebtPaymentStatus,
    pub paid_date: Option<Date>,
    /// Трата, которую создала оплата: расход в статье долга. Только живая трата.
    pub transaction_id: Option<TxId>,
}

/// Долг со всем графиком.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DebtRecord {
    pub id: DebtId,
    pub lender: String,
    pub amount: Money,
    pub taken_month: YearMonth,
    pub taken_date: Option<Date>,
    pub category_id: Option<CategoryId>,
    pub transaction_id: Option<TxId>,
    pub comment: Option<String>,
    /// Все платежи оплачены.
    pub closed: bool,
    pub payments: Vec<DebtPaymentRecord>,
}

/// Поля нового долга. Сумма графика должна равняться сумме долга.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NewDebt {
    pub lender: String,
    pub amount: Money,
    pub taken_month: YearMonth,
    pub taken_date: Option<Date>,
    pub category_id: Option<CategoryId>,
    pub transaction_id: Option<TxId>,
    pub comment: Option<String>,
    pub schedule: Vec<(YearMonth, Money)>,
}

/// Правка долга; `None` — не менять, `Some(None)` — очистить. `schedule` заменяет только неоплаченные
/// строки: оплаченные не меняются, и вместе с ними график должен давать сумму долга.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct DebtPatch {
    pub lender: Option<String>,
    pub amount: Option<Money>,
    pub category_id: Option<Option<CategoryId>>,
    pub comment: Option<Option<String>>,
    pub schedule: Option<Vec<(YearMonth, Money)>>,
}

fn validate_lender(lender: &str) -> Result<&str, StorageError> {
    let lender = lender.trim();
    if lender.is_empty() {
        Err(StorageError::Invalid("debt.lender_empty"))
    } else {
        Ok(lender)
    }
}

fn schedule_error<E>(_: E) -> StorageError {
    StorageError::Invalid("debt.schedule")
}

fn map_debt(row: &Row<'_>) -> Result<DebtRecord, StorageError> {
    let taken_month: String = row.get(3)?;
    let taken_date: Option<String> = row.get(4)?;
    Ok(DebtRecord {
        id: DebtId(row.get(0)?),
        lender: row.get(1)?,
        amount: Money::from_kopecks(row.get(2)?),
        taken_month: parse_month(&taken_month)?,
        taken_date: taken_date.as_deref().map(parse_date).transpose()?,
        category_id: row.get::<_, Option<i64>>(5)?.map(CategoryId),
        transaction_id: row.get::<_, Option<i64>>(6)?.map(TxId),
        comment: row.get(7)?,
        closed: row.get::<_, Option<String>>(8)?.is_some(),
        payments: Vec::new(),
    })
}

impl Db {
    /// Долг с графиком.
    ///
    /// # Errors
    /// `NotFound`, если долга нет или он удалён.
    pub fn debt(&self, id: DebtId) -> Result<DebtRecord, StorageError> {
        let mut stmt = self
            .conn
            .prepare_cached(&format!("{SELECT_DEBT} v_debts WHERE id = ?1"))?;
        let mut rows = stmt.query([id.0])?;
        let mut debt = match rows.next()? {
            Some(row) => map_debt(row)?,
            None => return Err(StorageError::NotFound),
        };
        debt.payments = self.debt_payments_of(id)?;
        Ok(debt)
    }

    /// Долги: открытые первыми; закрытые — только по запросу.
    ///
    /// # Errors
    /// Ошибка SQLite или повреждённая строка.
    pub fn debts(&self, include_closed: bool) -> Result<Vec<DebtRecord>, StorageError> {
        let filter = if include_closed {
            ""
        } else {
            "WHERE closed_at IS NULL"
        };
        let mut stmt = self.conn.prepare_cached(&format!(
            "{SELECT_DEBT} v_debts {filter} ORDER BY closed_at IS NOT NULL, taken_month, id"
        ))?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_debt(row)?);
        }
        for debt in &mut out {
            debt.payments = self.debt_payments_of(debt.id)?;
        }
        Ok(out)
    }

    fn debt_payments_of(&self, id: DebtId) -> Result<Vec<DebtPaymentRecord>, StorageError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT p.id, p.month, p.amount, p.status, p.paid_date, t.id
             FROM debt_payments p
             LEFT JOIN transactions t ON t.id = p.transaction_id AND t.deleted_at IS NULL
             WHERE p.debt_id = ?1 ORDER BY p.month",
        )?;
        let mut rows = stmt.query([id.0])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let month: String = row.get(1)?;
            let status: String = row.get(3)?;
            let paid_date: Option<String> = row.get(4)?;
            out.push(DebtPaymentRecord {
                id: row.get(0)?,
                month: parse_month(&month)?,
                amount: Money::from_kopecks(row.get(2)?),
                status: payment_status_from_str(&status)?,
                paid_date: paid_date.as_deref().map(parse_date).transpose()?,
                transaction_id: row.get::<_, Option<i64>>(5)?.map(TxId),
            });
        }
        Ok(out)
    }

    /// Создаёт долг и плановые строки графика.
    ///
    /// # Errors
    /// `Invalid`: пустое имя, сумма вне допустимой, дата не из месяца займа, график не равен сумме
    /// долга (`debt.schedule`); `NotFound`: категории или траты нет.
    pub fn debt_create(
        &mut self,
        input: &NewDebt,
        now: Timestamp,
    ) -> Result<DebtRecord, StorageError> {
        let lender = validate_lender(&input.lender)?;
        validate_amount(input.amount)?;
        if let Some(date) = input.taken_date
            && month_of(date)? != input.taken_month
        {
            return Err(StorageError::Invalid("debt.date_month_mismatch"));
        }
        if let Some(category) = input.category_id {
            self.category(category)?;
        }
        // Строки графика ведут траты в статье долга: проверяем статью и название до записи, чтобы
        // ошибка не оставила долг без трат.
        let expense_category = match input.transaction_id {
            None => input.category_id,
            Some(_) => None,
        };
        if let Some(category) = expense_category {
            self.require_active_category(category)?;
            validate_title(lender)?;
        }
        if let Some(tx) = input.transaction_id {
            self.ensure_live("transactions", tx.0)?;
            let linked: bool = self.conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM v_debts WHERE transaction_id = ?1)",
                [tx.0],
                |r| r.get(0),
            )?;
            if linked {
                return Err(StorageError::Conflict("debt.transaction_linked"));
            }
        }
        validate_schedule(input.amount, input.taken_month, &input.schedule)
            .map_err(schedule_error)?;

        let stamp = stamp(now);
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO debts (lender, amount, taken_month, taken_date, category_id, transaction_id,
                                comment, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                lender,
                input.amount.kopecks(),
                input.taken_month.to_string(),
                input.taken_date.map(|d| d.to_string()),
                input.category_id.map(|c| c.0),
                input.transaction_id.map(|t| t.0),
                input.comment,
                stamp
            ],
        )?;
        let id = tx.last_insert_rowid();
        for (month, amount) in &input.schedule {
            tx.execute(
                "INSERT INTO debt_payments (debt_id, month, amount, status) VALUES (?1, ?2, ?3, 'planned')",
                params![id, month.to_string(), amount.kopecks()],
            )?;
        }
        sync_payment_expenses(&tx, id, lender, expense_category, &stamp)?;
        tx.commit()?;
        self.debt(DebtId(id))
    }

    /// Создаёт долг из траты: сумма, статья, месяц и дата берутся из неё.
    ///
    /// # Errors
    /// `NotFound`, если траты нет; остальное как у [`Db::debt_create`].
    pub fn debt_create_from_transaction(
        &mut self,
        tx_id: TxId,
        lender: &str,
        schedule: Vec<(YearMonth, Money)>,
        now: Timestamp,
    ) -> Result<DebtRecord, StorageError> {
        let t = self.transaction(tx_id)?;
        self.debt_create(
            &NewDebt {
                lender: lender.to_owned(),
                amount: t.amount,
                taken_month: t.month,
                taken_date: t.date,
                category_id: Some(t.category_id),
                transaction_id: Some(tx_id),
                comment: None,
                schedule,
            },
            now,
        )
    }

    /// Правит долг. Оплаченные строки графика не меняются.
    ///
    /// Плановые траты неоплаченных строк следуют за долгом: график пересоздаёт их, название и статья
    /// обновляют, снятая статья убирает. Всё — одной транзакцией.
    ///
    /// # Errors
    /// `NotFound`; `Invalid` (`debt.schedule`), если новая сумма требует нового графика или график с
    /// оплаченными строками не равен сумме долга.
    pub fn debt_update(
        &mut self,
        id: DebtId,
        patch: &DebtPatch,
        now: Timestamp,
    ) -> Result<DebtRecord, StorageError> {
        let current = self.debt(id)?;
        let lender = match &patch.lender {
            Some(l) => validate_lender(l)?.to_owned(),
            None => current.lender.clone(),
        };
        let amount = patch.amount.unwrap_or(current.amount);
        validate_amount(amount)?;
        let category = match patch.category_id {
            Some(c) => c,
            None => current.category_id,
        };
        if let Some(category) = category {
            self.category(category)?;
        }
        let expense_category = match current.transaction_id {
            None => category,
            Some(_) => None,
        };
        if expense_category.is_some() {
            validate_title(&lender)?;
        }
        // Архивную статью проверяем, только когда её выбрали сейчас: правка комментария долга со
        // старой архивной статьёй не должна падать.
        if let (Some(Some(chosen)), Some(_)) = (patch.category_id, expense_category) {
            self.require_active_category(chosen)?;
        }
        let comment = match &patch.comment {
            Some(c) => c.clone(),
            None => current.comment.clone(),
        };

        // Новый график заменяет только неоплаченные строки; оплаченные остаются как были.
        let paid: Vec<(YearMonth, Money)> = current
            .payments
            .iter()
            .filter(|p| p.status == DebtPaymentStatus::Paid)
            .map(|p| (p.month, p.amount))
            .collect();
        let replace_schedule = patch.schedule.is_some() || amount != current.amount;
        let unpaid: Vec<(YearMonth, Money)> = match &patch.schedule {
            Some(rows) => rows.clone(),
            None if amount != current.amount => {
                return Err(StorageError::Invalid("debt.schedule"));
            }
            None => Vec::new(),
        };
        if replace_schedule {
            let mut full = paid.clone();
            full.extend(unpaid.iter().copied());
            validate_schedule(amount, current.taken_month, &full).map_err(schedule_error)?;
        }

        let stamp = stamp(now);
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE debts SET lender = ?2, amount = ?3, category_id = ?4, comment = ?5, updated_at = ?6
             WHERE id = ?1",
            params![
                id.0,
                lender,
                amount.kopecks(),
                category.map(|c| c.0),
                comment,
                stamp
            ],
        )?;
        if replace_schedule {
            soft_delete_planned_expenses(&tx, id.0, &stamp)?;
            tx.execute(
                "DELETE FROM debt_payments WHERE debt_id = ?1 AND status = 'planned'",
                [id.0],
            )?;
            for (month, value) in &unpaid {
                tx.execute(
                    "INSERT INTO debt_payments (debt_id, month, amount, status) VALUES (?1, ?2, ?3, 'planned')",
                    params![id.0, month.to_string(), value.kopecks()],
                )?;
            }
        }
        sync_payment_expenses(&tx, id.0, &lender, expense_category, &stamp)?;
        refresh_closed(&tx, id, now)?;
        tx.commit()?;
        self.debt(id)
    }

    /// Отмечает строку графика оплаченной или возвращает её в план. Долг закрывается сам, когда
    /// оплачены все строки.
    ///
    /// Строка долга, заведённого в «Долгах» со статьёй, ведёт трату в этой статье: в плане — «План»,
    /// после оплаты — «Оплачено», при возврате в план снова «План». Долг из траты расход не
    /// дублирует: покупка уже записана тратой.
    ///
    /// # Errors
    /// `NotFound`, если строки нет или её долг удалён; `Invalid`, если для новой траты статья в
    /// архиве.
    pub fn debt_payment_set_status(
        &mut self,
        payment_id: i64,
        status: DebtPaymentStatus,
        paid_date: Option<Date>,
        now: Timestamp,
    ) -> Result<DebtRecord, StorageError> {
        let debt_id: i64 = {
            let mut stmt = self.conn.prepare_cached(
                "SELECT p.debt_id FROM debt_payments p JOIN v_debts d ON d.id = p.debt_id
                 WHERE p.id = ?1",
            )?;
            let mut rows = stmt.query([payment_id])?;
            match rows.next()? {
                Some(row) => row.get(0)?,
                None => return Err(StorageError::NotFound),
            }
        };
        let debt = self.debt(DebtId(debt_id))?;
        let payment = *debt
            .payments
            .iter()
            .find(|p| p.id == payment_id)
            .ok_or(StorageError::NotFound)?;
        let category = payment_category(&debt);
        if let (Some(category), None) = (category, payment.transaction_id) {
            self.require_active_category(category)?;
            validate_title(&debt.lender)?;
        }

        let date = match status {
            DebtPaymentStatus::Paid => paid_date.map(|d| d.to_string()),
            DebtPaymentStatus::Planned => None,
        };
        let (tx_status, tx_date) = match status {
            DebtPaymentStatus::Paid => (
                TxStatus::Paid,
                paid_date
                    .filter(|d| month_of(*d).is_ok_and(|m| m == payment.month))
                    .map(|d| d.to_string()),
            ),
            DebtPaymentStatus::Planned => (TxStatus::Planned, None),
        };
        let stamp = stamp(now);
        let tx = self.conn.transaction()?;
        let expense: Option<i64> = match payment.transaction_id {
            Some(tx_id) => {
                tx.execute(
                    "UPDATE transactions SET status = ?2, date = ?3, updated_at = ?4 WHERE id = ?1",
                    params![tx_id.0, status_str(tx_status), tx_date, stamp],
                )?;
                Some(tx_id.0)
            }
            None => category
                .map(|category| {
                    insert_expense(
                        &tx,
                        &payment.month.to_string(),
                        tx_date.as_deref(),
                        category.0,
                        &debt.lender,
                        payment.amount.kopecks(),
                        tx_status,
                        &stamp,
                    )
                })
                .transpose()?,
        };
        tx.execute(
            "UPDATE debt_payments SET status = ?2, paid_date = ?3, transaction_id = ?4 WHERE id = ?1",
            params![payment_id, payment_status_str(status), date, expense],
        )?;
        refresh_closed(&tx, DebtId(debt_id), now)?;
        tx.commit()?;
        self.debt(DebtId(debt_id))
    }

    /// Мягкое удаление долга (для отмены в UI). Плановые траты неоплаченных строк уходят вместе с
    /// ним; оплаченные — факт, остаются.
    ///
    /// # Errors
    /// `NotFound`.
    pub fn debt_delete(&mut self, id: DebtId, now: Timestamp) -> Result<(), StorageError> {
        let stamp = stamp(now);
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "UPDATE debts SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
            params![id.0, stamp],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound);
        }
        soft_delete_planned_expenses(&tx, id.0, &stamp)?;
        tx.commit()?;
        Ok(())
    }

    /// Возвращает удалённый долг вместе с плановыми тратами, которые ушли с ним: траты, удалённые
    /// пользователем отдельно, остаются удалёнными.
    ///
    /// # Errors
    /// `NotFound`; `Conflict`, если трата не может вернуться (тогда долг тоже не возвращается).
    pub fn debt_restore(&mut self, id: DebtId, now: Timestamp) -> Result<DebtRecord, StorageError> {
        let deleted_at: Option<String> = {
            let mut stmt = self
                .conn
                .prepare_cached("SELECT deleted_at FROM debts WHERE id = ?1")?;
            let mut rows = stmt.query([id.0])?;
            match rows.next()? {
                Some(row) => row.get(0)?,
                None => return Err(StorageError::NotFound),
            }
        };
        let Some(deleted_at) = deleted_at else {
            return Err(StorageError::NotFound);
        };
        let stamp = stamp(now);
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE debts SET deleted_at = NULL, updated_at = ?2 WHERE id = ?1",
            params![id.0, stamp],
        )?;
        tx.execute(
            "UPDATE transactions SET deleted_at = NULL, updated_at = ?3
             WHERE deleted_at = ?2 AND id IN (
                 SELECT transaction_id FROM debt_payments
                 WHERE debt_id = ?1 AND status = 'planned' AND transaction_id IS NOT NULL)",
            params![id.0, deleted_at, stamp],
        )
        .map_err(|e| {
            let e = StorageError::from(e);
            if e.is_constraint() {
                StorageError::Conflict("record.duplicate")
            } else {
                e
            }
        })?;
        tx.commit()?;
        self.debt(id)
    }
}

/// Создаёт трату строки графика в конце блока её статьи и месяца; возвращает id.
#[allow(
    clippy::too_many_arguments,
    reason = "колонки одной вставки; своя структура ради одного вызова не нужна"
)]
fn insert_expense(
    conn: &Connection,
    month: &str,
    date: Option<&str>,
    category_id: i64,
    title: &str,
    amount: i64,
    status: TxStatus,
    stamp: &str,
) -> Result<i64, StorageError> {
    let sort_key: i64 = conn.query_row(
        "SELECT COALESCE(max(sort_key) + 1, 0) FROM transactions
         WHERE month = ?1 AND category_id = ?2 AND deleted_at IS NULL",
        params![month, category_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO transactions
             (month, date, category_id, title, amount, status, comment, source, sort_key,
              created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?9, ?9)",
        params![
            month,
            date,
            category_id,
            title,
            amount,
            status_str(status),
            RecordSource::Manual.as_str(),
            sort_key,
            stamp
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Мягко удаляет траты неоплаченных строк долга.
fn soft_delete_planned_expenses(
    conn: &Connection,
    debt_id: i64,
    stamp: &str,
) -> Result<(), StorageError> {
    conn.execute(
        "UPDATE transactions SET deleted_at = ?2, updated_at = ?2
         WHERE deleted_at IS NULL AND id IN (
             SELECT transaction_id FROM debt_payments
             WHERE debt_id = ?1 AND status = 'planned' AND transaction_id IS NOT NULL)",
        params![debt_id, stamp],
    )?;
    Ok(())
}

/// Приводит плановые траты неоплаченных строк в соответствие с долгом: создаёт недостающие,
/// обновляет название и статью, убирает, если у долга нет статьи для трат.
fn sync_payment_expenses(
    conn: &Connection,
    debt_id: i64,
    lender: &str,
    category: Option<CategoryId>,
    stamp: &str,
) -> Result<(), StorageError> {
    type Row = (i64, String, i64, Option<i64>, Option<String>, Option<i64>);
    let rows: Vec<Row> = {
        let mut stmt = conn.prepare_cached(
            "SELECT p.id, p.month, p.amount, t.id, t.title, t.category_id
             FROM debt_payments p
             LEFT JOIN transactions t ON t.id = p.transaction_id AND t.deleted_at IS NULL
             WHERE p.debt_id = ?1 AND p.status = 'planned' ORDER BY p.month",
        )?;
        stmt.query_map([debt_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<Result<_, _>>()?
    };
    for (payment_id, month, amount, tx_id, title, tx_category) in rows {
        match (category, tx_id) {
            (Some(category), None) => {
                let created = insert_expense(
                    conn,
                    &month,
                    None,
                    category.0,
                    lender,
                    amount,
                    TxStatus::Planned,
                    stamp,
                )?;
                conn.execute(
                    "UPDATE debt_payments SET transaction_id = ?2 WHERE id = ?1",
                    params![payment_id, created],
                )?;
            }
            (Some(category), Some(tx_id)) => {
                if title.as_deref() != Some(lender) || tx_category != Some(category.0) {
                    let moved = tx_category != Some(category.0);
                    let sort_key: Option<i64> = if moved {
                        Some(conn.query_row(
                            "SELECT COALESCE(max(sort_key) + 1, 0) FROM transactions
                             WHERE month = ?1 AND category_id = ?2 AND deleted_at IS NULL",
                            params![month, category.0],
                            |r| r.get(0),
                        )?)
                    } else {
                        None
                    };
                    conn.execute(
                        "UPDATE transactions SET title = ?2, category_id = ?3, updated_at = ?4,
                             sort_key = COALESCE(?5, sort_key)
                         WHERE id = ?1",
                        params![tx_id, lender, category.0, stamp, sort_key],
                    )?;
                }
            }
            (None, Some(tx_id)) => {
                conn.execute(
                    "UPDATE transactions SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1",
                    params![tx_id, stamp],
                )?;
                conn.execute(
                    "UPDATE debt_payments SET transaction_id = NULL WHERE id = ?1",
                    [payment_id],
                )?;
            }
            (None, None) => {}
        }
    }
    Ok(())
}

/// Правка траты строки графика не должна ломать учёт: сумму и месяц задаёт график, а «Незапланировано»
/// вывело бы платёж из плана месяца.
pub(crate) fn check_payment_expense_edit(
    conn: &Connection,
    tx_id: TxId,
    month_or_amount_changed: bool,
    status: TxStatus,
) -> Result<(), StorageError> {
    let linked: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM debt_payments p JOIN v_debts d ON d.id = p.debt_id
                        WHERE p.transaction_id = ?1)",
        [tx_id.0],
        |r| r.get(0),
    )?;
    if linked && (month_or_amount_changed || status == TxStatus::Unplanned) {
        return Err(StorageError::Invalid("debt.payment_expense_locked"));
    }
    Ok(())
}

/// Статус траты строки графика, выставленный в расходах, переносится на строку: «Оплачено» — оплачена,
/// любой другой — в плане; долг закрывается или открывается заново.
pub(crate) fn sync_payment_from_expense(
    conn: &Connection,
    tx_id: TxId,
    status: TxStatus,
    date: Option<Date>,
    now: Timestamp,
) -> Result<(), StorageError> {
    let debt_id: Option<i64> = {
        let mut stmt = conn.prepare_cached(
            "SELECT p.debt_id FROM debt_payments p JOIN v_debts d ON d.id = p.debt_id
             WHERE p.transaction_id = ?1",
        )?;
        let mut rows = stmt.query([tx_id.0])?;
        match rows.next()? {
            Some(row) => Some(row.get(0)?),
            None => None,
        }
    };
    let Some(debt_id) = debt_id else {
        return Ok(());
    };
    let (payment_status, paid_date) = if status == TxStatus::Paid {
        (DebtPaymentStatus::Paid, date.map(|d| d.to_string()))
    } else {
        (DebtPaymentStatus::Planned, None)
    };
    conn.execute(
        "UPDATE debt_payments SET status = ?2, paid_date = ?3 WHERE transaction_id = ?1",
        params![tx_id.0, payment_status_str(payment_status), paid_date],
    )?;
    refresh_closed(conn, DebtId(debt_id), now)
}

/// Статья, в которой строки графика ведут траты: только у долга со статьёй и без траты-источника.
fn payment_category(debt: &DebtRecord) -> Option<CategoryId> {
    match debt.transaction_id {
        None => debt.category_id,
        Some(_) => None,
    }
}

/// `closed_at` ставится, когда оплачена вся сумма долга, и снимается, если оплату отменили.
fn refresh_closed(
    conn: &rusqlite::Connection,
    id: DebtId,
    now: Timestamp,
) -> Result<(), StorageError> {
    let (amount, paid): (i64, i64) = conn.query_row(
        "SELECT amount, (SELECT COALESCE(SUM(amount), 0) FROM debt_payments
                         WHERE debt_id = debts.id AND status = 'paid')
         FROM debts WHERE id = ?1",
        [id.0],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    // Решение — в core; хранилище только записывает отметку.
    let closed = debt_is_closed(Money::from_kopecks(amount), Money::from_kopecks(paid));
    conn.execute(
        "UPDATE debts SET closed_at = CASE WHEN ?3 THEN COALESCE(closed_at, ?2) ELSE NULL END
         WHERE id = ?1",
        params![id.0, stamp(now), closed],
    )?;
    Ok(())
}
