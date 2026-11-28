import { beforeEach, expect, test } from 'vitest';
import { budgetHandlers, mockDebtExpenses, mockTransactionById, resetMockBudget } from './budget';
import { createDebtHandlers } from './debts';

const debts = createDebtHandlers(mockTransactionById, mockDebtExpenses);

beforeEach(() => {
  resetMockBudget();
});

const input = (categoryId: number | null) => ({
  lender: 'Кредит на телефон',
  amount: 300_000,
  takenMonth: '2026-10',
  takenDate: null,
  categoryId,
  comment: null,
  schedule: [
    { month: '2026-11', amount: 100_000 },
    { month: '2026-12', amount: 100_000 },
    { month: '2027-01', amount: 100_000 }
  ]
});

const plannedOf = (month: string) =>
  budgetHandlers.tx_list({ month }).filter((t) => t.title === 'Кредит на телефон');

test('долг со статьёй ведёт плановую трату на каждую строку графика', async () => {
  const category = budgetHandlers.tx_list({ month: '2026-09' })[0]?.categoryId ?? 1;
  await debts.debts_create({ input: input(category) });
  expect(plannedOf('2026-11')).toMatchObject([{ status: 'planned', amount: 100_000 }]);
  expect(plannedOf('2027-01')).toHaveLength(1);
  // платежи с тратой не дублируются строкой погашений плана
  expect(budgetHandlers.plan_month({ month: '2026-11' }).repayments).toHaveLength(0);
});

test('«Оплачено» переводит трату в «Оплачено», возврат — обратно в «План»', async () => {
  const category = budgetHandlers.tx_list({ month: '2026-09' })[0]?.categoryId ?? 1;
  const debt = await debts.debts_create({ input: input(category) });
  const [first] = debt.payments;
  if (first === undefined) throw new Error('нет строк графика');
  await debts.debt_payment_set_status({
    paymentId: first.id,
    status: 'paid',
    paidDate: '2026-11-03'
  });
  expect(plannedOf('2026-11')).toMatchObject([{ status: 'paid', date: '2026-11-03' }]);
  await debts.debt_payment_set_status({ paymentId: first.id, status: 'planned', paidDate: null });
  expect(plannedOf('2026-11')).toMatchObject([{ status: 'planned', date: null }]);
});

test('удаление долга убирает плановые траты, долг без статьи трат не ведёт', async () => {
  const category = budgetHandlers.tx_list({ month: '2026-09' })[0]?.categoryId ?? 1;
  const debt = await debts.debts_create({ input: input(category) });
  await debts.debts_delete({ id: debt.id });
  expect(plannedOf('2026-11')).toHaveLength(0);
  await debts.debts_create({ input: input(null) });
  expect(plannedOf('2026-11')).toHaveLength(0);
  expect(budgetHandlers.plan_month({ month: '2026-11' }).repayments).toHaveLength(1);
});
