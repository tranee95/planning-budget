//! Долги и графики погашений в хранилище: правила графика, закрытие, мягкое удаление,
//! учёт в наборе данных для расчётов.

#![allow(
    clippy::unwrap_used,
    reason = "тестовый файл: паника и есть провал теста"
)]

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use planning_budget_core::calc::Ledger;
use planning_budget_core::{
    CategoryId, DebtPaymentStatus, IncomeStatus, Money, TxStatus, YearMonth,
};
use planning_budget_storage::{
    Db, DebtPatch, NewDebt, NewIncome, NewTransaction, RecordSource, StorageError,
};
use tempfile::TempDir;

const KEY: [u8; 32] = [7; 32];

fn now() -> Timestamp {
    "2026-10-01T12:00:00Z".parse::<Timestamp>().unwrap()
}

fn ym(s: &str) -> YearMonth {
    YearMonth::parse(s).unwrap()
}

fn rub(r: i64) -> Money {
    Money::from_kopecks(r * 100)
}

fn seeded() -> (TempDir, Db) {
    let dir = TempDir::new().unwrap();
    let mut db = Db::create(&dir.path().join("budget.db"), &KEY).unwrap();
    db.seed_defaults(now()).unwrap();
    (dir, db)
}

fn clothes(db: &Db) -> CategoryId {
    db.category_id_by_name("Одежда").unwrap().unwrap()
}

fn new_debt(db: &Db, schedule: Vec<(YearMonth, Money)>) -> NewDebt {
    NewDebt {
        lender: "Кредитная карта".to_owned(),
        amount: rub(30_000),
        taken_month: ym("2026-10"),
        taken_date: None,
        category_id: Some(clothes(db)),
        transaction_id: None,
        comment: None,
        schedule,
    }
}

fn three_parts() -> Vec<(YearMonth, Money)> {
    vec![
        (ym("2026-11"), rub(10_000)),
        (ym("2026-12"), rub(10_000)),
        (ym("2027-01"), rub(10_000)),
    ]
}

fn invalid(err: StorageError, key: &str) -> bool {
    matches!(err, StorageError::Invalid(k) if k == key)
}

#[test]
fn create_stores_debt_with_planned_schedule() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    assert_eq!(debt.amount, rub(30_000));
    assert_eq!(debt.payments.len(), 3);
    assert!(
        debt.payments
            .iter()
            .all(|p| p.status == DebtPaymentStatus::Planned)
    );
    assert!(!debt.closed);
    assert_eq!(db.debts(false).unwrap().len(), 1);
}

#[test]
fn schedule_must_add_up_and_start_no_earlier_than_the_loan() {
    let (_dir, mut db) = seeded();
    let short = vec![(ym("2026-11"), rub(10_000))];
    let err = db.debt_create(&new_debt(&db, short), now()).unwrap_err();
    assert!(invalid(err, "debt.schedule"));

    let early = vec![(ym("2026-09"), rub(30_000))];
    let err = db.debt_create(&new_debt(&db, early), now()).unwrap_err();
    assert!(invalid(err, "debt.schedule"));

    let duplicate = vec![(ym("2026-11"), rub(15_000)), (ym("2026-11"), rub(15_000))];
    let err = db
        .debt_create(&new_debt(&db, duplicate), now())
        .unwrap_err();
    assert!(invalid(err, "debt.schedule"));
    assert!(db.debts(true).unwrap().is_empty(), "ничего не записалось");
}

#[test]
fn lender_amount_and_date_are_validated() {
    let (_dir, mut db) = seeded();
    let mut empty = new_debt(&db, three_parts());
    empty.lender = "   ".to_owned();
    assert!(invalid(
        db.debt_create(&empty, now()).unwrap_err(),
        "debt.lender_empty"
    ));

    let mut zero = new_debt(&db, three_parts());
    zero.amount = Money::ZERO;
    assert!(db.debt_create(&zero, now()).is_err());

    let mut wrong_date = new_debt(&db, three_parts());
    wrong_date.taken_date = Some("2026-09-15".parse::<Date>().unwrap());
    assert!(invalid(
        db.debt_create(&wrong_date, now()).unwrap_err(),
        "debt.date_month_mismatch"
    ));
}

#[test]
fn paying_every_row_closes_the_debt_and_reverting_reopens_it() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let ids: Vec<i64> = debt.payments.iter().map(|p| p.id).collect();
    for id in &ids {
        db.debt_payment_set_status(*id, DebtPaymentStatus::Paid, None, now())
            .unwrap();
    }
    assert!(db.debt(debt.id).unwrap().closed);
    assert!(
        db.debts(false).unwrap().is_empty(),
        "закрытые скрыты по умолчанию"
    );
    assert_eq!(db.debts(true).unwrap().len(), 1);

    let reopened = db
        .debt_payment_set_status(ids[2], DebtPaymentStatus::Planned, None, now())
        .unwrap();
    assert!(!reopened.closed);
}

#[test]
fn update_keeps_paid_rows_and_replaces_only_the_unpaid_ones() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    db.debt_payment_set_status(debt.payments[0].id, DebtPaymentStatus::Paid, None, now())
        .unwrap();

    // Оставшиеся 20 000 ₽ раскладываются на один платёж в феврале.
    let patch = DebtPatch {
        schedule: Some(vec![(ym("2027-02"), rub(20_000))]),
        ..DebtPatch::default()
    };
    let updated = db.debt_update(debt.id, &patch, now()).unwrap();
    let months: Vec<String> = updated
        .payments
        .iter()
        .map(|p| p.month.to_string())
        .collect();
    assert_eq!(months, vec!["2026-11", "2027-02"]);
    assert_eq!(updated.payments[0].status, DebtPaymentStatus::Paid);

    // График без оплаченной части не сходится с суммой долга.
    let bad = DebtPatch {
        schedule: Some(vec![(ym("2027-03"), rub(30_000))]),
        ..DebtPatch::default()
    };
    assert!(invalid(
        db.debt_update(debt.id, &bad, now()).unwrap_err(),
        "debt.schedule"
    ));
}

#[test]
fn changing_the_amount_requires_a_new_schedule() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let only_amount = DebtPatch {
        amount: Some(rub(60_000)),
        ..DebtPatch::default()
    };
    assert!(invalid(
        db.debt_update(debt.id, &only_amount, now()).unwrap_err(),
        "debt.schedule"
    ));

    let with_schedule = DebtPatch {
        amount: Some(rub(60_000)),
        schedule: Some(vec![
            (ym("2026-11"), rub(30_000)),
            (ym("2026-12"), rub(30_000)),
        ]),
        ..DebtPatch::default()
    };
    let updated = db.debt_update(debt.id, &with_schedule, now()).unwrap();
    assert_eq!(updated.amount, rub(60_000));
    assert_eq!(updated.payments.len(), 2);
}

#[test]
fn metadata_edit_does_not_touch_the_schedule() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let patch = DebtPatch {
        lender: Some("Брат".to_owned()),
        comment: Some(Some("до зарплаты".to_owned())),
        category_id: Some(None),
        ..DebtPatch::default()
    };
    let updated = db.debt_update(debt.id, &patch, now()).unwrap();
    assert_eq!(updated.lender, "Брат");
    assert_eq!(updated.comment.as_deref(), Some("до зарплаты"));
    assert_eq!(updated.category_id, None);
    // Без статьи плановые траты строк убраны; сам график не тронут.
    assert!(updated.payments.iter().all(|p| p.transaction_id.is_none()));
    let schedule = |d: &planning_budget_storage::DebtRecord| {
        d.payments
            .iter()
            .map(|p| (p.month, p.amount, p.status))
            .collect::<Vec<_>>()
    };
    assert_eq!(schedule(&updated), schedule(&debt));
}

#[test]
fn delete_hides_the_debt_and_restore_brings_it_back() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    db.debt_delete(debt.id, now()).unwrap();
    assert!(matches!(db.debt(debt.id), Err(StorageError::NotFound)));
    assert!(
        db.dataset(ym("2026-10"), ym("2026-12"))
            .unwrap()
            .debts
            .is_empty()
    );
    let restored = db.debt_restore(debt.id, now()).unwrap();
    assert_eq!(restored.payments.len(), 3);
}

#[test]
fn debt_from_a_transaction_takes_amount_category_and_month_from_it() {
    let (_dir, mut db) = seeded();
    let category = clothes(&db);
    let tx = db
        .transaction_create(
            &NewTransaction {
                month: ym("2026-10"),
                date: Some("2026-10-05".parse().unwrap()),
                category_id: category,
                title: "Куртка".to_owned(),
                amount: rub(30_000),
                status: TxStatus::Debt,
                comment: None,
                source: RecordSource::Manual,
            },
            now(),
        )
        .unwrap();
    let debt = db
        .debt_create_from_transaction(tx.id, "Кредитная карта", three_parts(), now())
        .unwrap();
    assert_eq!(debt.amount, rub(30_000));
    assert_eq!(debt.taken_month, ym("2026-10"));
    assert_eq!(debt.category_id, Some(category));
    assert_eq!(debt.transaction_id, Some(tx.id));
    assert_eq!(debt.taken_date, Some("2026-10-05".parse().unwrap()));
}

#[test]
fn dataset_feeds_borrowed_and_repaid_into_free() {
    let (_dir, mut db) = seeded();
    db.income_create(
        &NewIncome {
            month: ym("2026-10"),
            date: None,
            source_name: "Зарплата".to_owned(),
            amount: rub(100_000),
            status: IncomeStatus::Received,
            comment: None,
            source: RecordSource::Manual,
        },
        now(),
    )
    .unwrap();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    db.debt_payment_set_status(debt.payments[0].id, DebtPaymentStatus::Paid, None, now())
        .unwrap();

    let data = db.dataset(ym("2026-10"), ym("2026-12")).unwrap();
    let ledger = Ledger::new(&data).unwrap();
    let october = ledger.month_summary(ym("2026-10")).unwrap();
    assert_eq!(october.borrowed, rub(30_000));
    assert_eq!(october.free, rub(130_000), "заём — источник денег месяца");
    let november = ledger.month_summary(ym("2026-11")).unwrap();
    assert_eq!(
        november.repaid,
        Money::ZERO,
        "платёж записан тратой, а не погашением"
    );
    assert_eq!(november.expenses, rub(10_000));
    assert_eq!(
        november.free,
        Money::from_kopecks(-1_000_000),
        "из свободного остатка платёж вычтен один раз"
    );
}

#[test]
fn planned_expense_per_row_becomes_paid_and_returns_to_plan_on_revert() {
    let (_dir, mut db) = seeded();
    let category = clothes(&db);
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let planned_tx = debt.payments[0]
        .transaction_id
        .expect("строка графика сразу ведёт плановую трату");
    assert_eq!(
        db.transaction(planned_tx).unwrap().status,
        TxStatus::Planned
    );
    let paid = db
        .debt_payment_set_status(
            debt.payments[0].id,
            DebtPaymentStatus::Paid,
            Some("2026-11-03".parse().unwrap()),
            now(),
        )
        .unwrap();
    let tx_id = paid.payments[0].transaction_id.expect("оплата ведёт трату");
    assert_eq!(
        tx_id, planned_tx,
        "оплата переводит ту же трату в «Оплачено»"
    );
    let tx = db.transaction(tx_id).unwrap();
    assert_eq!(tx.amount, rub(10_000));
    assert_eq!(tx.category_id, category);
    assert_eq!(tx.month, ym("2026-11"));
    assert_eq!(tx.status, TxStatus::Paid);
    assert_eq!(tx.title, "Кредитная карта");

    // Повторная отметка не плодит траты.
    let again = db
        .debt_payment_set_status(debt.payments[0].id, DebtPaymentStatus::Paid, None, now())
        .unwrap();
    assert_eq!(again.payments[0].transaction_id, Some(tx_id));

    let back = db
        .debt_payment_set_status(debt.payments[0].id, DebtPaymentStatus::Planned, None, now())
        .unwrap();
    assert_eq!(back.payments[0].transaction_id, Some(tx_id));
    assert_eq!(db.transaction(tx_id).unwrap().status, TxStatus::Planned);
    let data = db.dataset(ym("2026-11"), ym("2026-11")).unwrap();
    let november = Ledger::new(&data)
        .unwrap()
        .month_summary(ym("2026-11"))
        .unwrap();
    assert_eq!(
        november.expenses,
        rub(10_000),
        "статус «План» входит в расходы"
    );
    assert_eq!(november.repaid, Money::ZERO);
}

#[test]
fn deleting_the_payment_expense_turns_the_payment_back_into_a_repayment() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let paid = db
        .debt_payment_set_status(debt.payments[0].id, DebtPaymentStatus::Paid, None, now())
        .unwrap();
    db.transaction_delete(paid.payments[0].transaction_id.unwrap(), now())
        .unwrap();

    let data = db.dataset(ym("2026-11"), ym("2026-11")).unwrap();
    let november = Ledger::new(&data)
        .unwrap()
        .month_summary(ym("2026-11"))
        .unwrap();
    assert_eq!(november.expenses, Money::ZERO);
    assert_eq!(november.repaid, rub(10_000));
}

#[test]
fn paying_a_debt_made_from_a_transaction_adds_no_second_expense() {
    let (_dir, mut db) = seeded();
    let tx = db
        .transaction_create(
            &NewTransaction {
                month: ym("2026-10"),
                date: None,
                category_id: clothes(&db),
                title: "Куртка".to_owned(),
                amount: rub(30_000),
                status: TxStatus::Debt,
                comment: None,
                source: RecordSource::Manual,
            },
            now(),
        )
        .unwrap();
    let debt = db
        .debt_create_from_transaction(tx.id, "Кредитная карта", three_parts(), now())
        .unwrap();
    let paid = db
        .debt_payment_set_status(debt.payments[0].id, DebtPaymentStatus::Paid, None, now())
        .unwrap();
    assert_eq!(paid.payments[0].transaction_id, None);

    let data = db.dataset(ym("2026-10"), ym("2026-11")).unwrap();
    let ledger = Ledger::new(&data).unwrap();
    assert_eq!(
        ledger.month_summary(ym("2026-11")).unwrap().expenses,
        Money::ZERO
    );
    assert_eq!(
        ledger.month_summary(ym("2026-11")).unwrap().repaid,
        rub(10_000)
    );
}

#[test]
fn second_debt_from_the_same_transaction_is_a_conflict() {
    let (_dir, mut db) = seeded();
    let tx = db
        .transaction_create(
            &NewTransaction {
                month: ym("2026-10"),
                date: None,
                category_id: clothes(&db),
                title: "Куртка".to_owned(),
                amount: rub(30_000),
                status: TxStatus::Debt,
                comment: None,
                source: RecordSource::Manual,
            },
            now(),
        )
        .unwrap();
    db.debt_create_from_transaction(tx.id, "Карта", three_parts(), now())
        .unwrap();
    let err = db
        .debt_create_from_transaction(tx.id, "Карта", three_parts(), now())
        .unwrap_err();
    assert!(matches!(
        err,
        StorageError::Conflict("debt.transaction_linked")
    ));
}

#[test]
fn category_with_a_debt_cannot_be_deleted() {
    let (_dir, mut db) = seeded();
    db.debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let err = db.category_delete(clothes(&db)).unwrap_err();
    assert!(matches!(err, StorageError::Conflict("category.in_use")));
}

#[test]
fn moving_a_transaction_to_another_month_drops_its_planned_snapshot() {
    use planning_budget_storage::TransactionPatch;
    let (_dir, mut db) = seeded();
    let tx = db
        .transaction_create(
            &NewTransaction {
                month: ym("2026-10"),
                date: None,
                category_id: clothes(&db),
                title: "Куртка".to_owned(),
                amount: rub(5_000),
                status: TxStatus::Paid,
                comment: None,
                source: RecordSource::Manual,
            },
            now(),
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE transactions SET planned_amount = 500000 WHERE id = ?1",
            [tx.id.0],
        )
        .unwrap();
    let planned = |db: &Db| -> Option<i64> {
        db.conn()
            .query_row(
                "SELECT planned_amount FROM transactions WHERE id = ?1",
                [tx.id.0],
                |r| r.get(0),
            )
            .unwrap()
    };
    let same_month = TransactionPatch {
        title: Some("Куртка зимняя".to_owned()),
        ..TransactionPatch::default()
    };
    db.transaction_update(tx.id, &same_month, now()).unwrap();
    assert_eq!(planned(&db), Some(500_000));
    let moved = TransactionPatch {
        month: Some(ym("2026-11")),
        ..TransactionPatch::default()
    };
    db.transaction_update(tx.id, &moved, now()).unwrap();
    assert_eq!(planned(&db), None);
}

#[test]
fn schedule_change_recreates_planned_expenses_and_delete_restore_follows_the_debt() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let new_schedule = vec![(ym("2026-11"), rub(15_000)), (ym("2026-12"), rub(15_000))];
    let updated = db
        .debt_update(
            debt.id,
            &DebtPatch {
                schedule: Some(new_schedule),
                ..DebtPatch::default()
            },
            now(),
        )
        .unwrap();
    let planned = |db: &Db, month: &str| -> Vec<Money> {
        db.transactions_of_month(ym(month))
            .unwrap()
            .iter()
            .filter(|t| t.status == TxStatus::Planned)
            .map(|t| t.amount)
            .collect()
    };
    assert_eq!(planned(&db, "2026-11"), vec![rub(15_000)]);
    assert!(
        planned(&db, "2027-01").is_empty(),
        "старая строка января ушла вместе с тратой"
    );
    assert!(updated.payments.iter().all(|p| p.transaction_id.is_some()));

    db.debt_delete(debt.id, now()).unwrap();
    assert!(planned(&db, "2026-11").is_empty());
    db.debt_restore(debt.id, now()).unwrap();
    assert_eq!(planned(&db, "2026-11"), vec![rub(15_000)]);
}

#[test]
fn plan_copy_does_not_duplicate_debt_payment_expenses() {
    let (_dir, mut db) = seeded();
    db.debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let created = db
        .plan_copy_from(ym("2026-11"), ym("2027-02"), now())
        .unwrap();
    assert_eq!(created, 0, "плановые траты долга в копию не попадают");
}

fn planned_in(db: &Db, month: &str) -> Vec<Money> {
    db.transactions_of_month(ym(month))
        .unwrap()
        .iter()
        .filter(|t| t.status == TxStatus::Planned)
        .map(|t| t.amount)
        .collect()
}

#[test]
fn plan_copy_into_a_month_with_a_debt_payment_still_works() {
    let (_dir, mut db) = seeded();
    db.debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let food = db.category_id_by_name("Продукты").unwrap().unwrap();
    db.transaction_create(
        &NewTransaction {
            month: ym("2026-10"),
            date: None,
            category_id: food,
            title: "Продукты".to_owned(),
            amount: rub(5_000),
            status: TxStatus::Planned,
            comment: None,
            source: RecordSource::Manual,
        },
        now(),
    )
    .unwrap();
    // В ноябре уже есть плановая трата платежа: копирование не считает месяц занятым.
    let created = db
        .plan_copy_from(ym("2026-10"), ym("2026-11"), now())
        .unwrap();
    assert_eq!(created, 1);
    assert_eq!(planned_in(&db, "2026-11").len(), 2);
}

#[test]
fn archived_category_fails_creation_without_leaving_a_debt() {
    let (_dir, mut db) = seeded();
    let input = new_debt(&db, three_parts());
    db.category_archive(input.category_id.unwrap(), ym("2026-10"), now())
        .unwrap();
    let err = db.debt_create(&input, now()).unwrap_err();
    assert!(invalid(err, "record.category_archived"));
    assert!(db.debts(true).unwrap().is_empty());
}

#[test]
fn restoring_a_debt_keeps_manually_deleted_expenses_deleted() {
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    db.transaction_delete(debt.payments[0].transaction_id.unwrap(), now())
        .unwrap();
    let later = now() + SignedDuration::from_hours(1);
    db.debt_delete(debt.id, later).unwrap();
    db.debt_restore(debt.id, later + SignedDuration::from_hours(1))
        .unwrap();
    assert!(planned_in(&db, "2026-11").is_empty());
    assert_eq!(planned_in(&db, "2026-12"), vec![rub(10_000)]);
}

#[test]
fn editing_a_payment_expense_keeps_the_schedule_consistent() {
    use planning_budget_storage::TransactionPatch;
    let (_dir, mut db) = seeded();
    let debt = db
        .debt_create(&new_debt(&db, three_parts()), now())
        .unwrap();
    let tx_id = debt.payments[0].transaction_id.unwrap();
    for patch in [
        TransactionPatch {
            amount: Some(rub(1)),
            ..TransactionPatch::default()
        },
        TransactionPatch {
            month: Some(ym("2026-12")),
            ..TransactionPatch::default()
        },
        TransactionPatch {
            status: Some(TxStatus::Unplanned),
            ..TransactionPatch::default()
        },
    ] {
        let err = db.transaction_update(tx_id, &patch, now()).unwrap_err();
        assert!(invalid(err, "debt.payment_expense_locked"));
    }

    // «Оплачено» в расходах отмечает платёж, и долг закрывается вместе с последним.
    let paid = TransactionPatch {
        status: Some(TxStatus::Paid),
        ..TransactionPatch::default()
    };
    db.transaction_update(tx_id, &paid, now()).unwrap();
    assert_eq!(
        db.debt(debt.id).unwrap().payments[0].status,
        DebtPaymentStatus::Paid
    );
    let back = TransactionPatch {
        status: Some(TxStatus::Planned),
        ..TransactionPatch::default()
    };
    db.transaction_update(tx_id, &back, now()).unwrap();
    assert_eq!(
        db.debt(debt.id).unwrap().payments[0].status,
        DebtPaymentStatus::Planned
    );
}
