import { render, screen } from '@testing-library/svelte';
import { expect, test } from 'vitest';
import type { DebtDto } from '$lib/api/bindings';
import DebtsPanel from './DebtsPanel.svelte';

const debt = {
  id: 1,
  lender: 'Кредитная карта',
  amount: 3_000_000,
  takenMonth: '2026-09',
  takenDate: null,
  categoryId: null,
  transactionId: null,
  comment: null,
  closed: false,
  remaining: 2_000_000,
  paid: 1_000_000,
  paidBp: 3_333,
  nextPayment: { id: 2, month: '2026-11', amount: 1_000_000, status: 'planned', paidDate: null },
  payments: [
    { id: 1, month: '2026-10', amount: 1_000_000, status: 'paid', paidDate: '2026-10-05' },
    { id: 2, month: '2026-11', amount: 1_000_000, status: 'planned', paidDate: null },
    { id: 3, month: '2026-12', amount: 1_000_000, status: 'planned', paidDate: null }
  ]
} as DebtDto;

test('полоса долга: внесено из суммы, точка на каждый платёж графика', () => {
  render(DebtsPanel, { props: { debts: [debt] } });
  expect(screen.getByText(/внесено 10 000 ₽/)).toBeTruthy();
  expect(screen.getByRole('progressbar', { name: 'Кредитная карта: внесено' })).toBeTruthy();
  const marks = [...document.querySelectorAll<HTMLElement>('.mark')];
  expect(marks).toHaveLength(3);
  expect(marks.map((m) => m.classList.contains('paid'))).toEqual([true, false, false]);
  // Последний платёж закрывает долг: точка в конце полосы.
  expect(marks.at(-1)?.style.left).toBe('100%');
  expect(marks[0]?.title).toMatch(/^Октябрь 2026: 10\s000\s₽ · оплачено$/);
});

test('оплата не по порядку: точки закрашены там, куда дошла полоса', () => {
  // Оплачен только третий платёж: внесено 10 000 ₽ — полоса на трети, закрашена первая точка.
  const outOfOrder = {
    ...debt,
    payments: [
      { ...debt.payments[0], status: 'planned', paidDate: null },
      { ...debt.payments[1], status: 'planned', paidDate: null },
      { ...debt.payments[2], status: 'paid', paidDate: '2026-12-05' }
    ]
  } as DebtDto;
  render(DebtsPanel, { props: { debts: [outOfOrder] } });
  const marks = [...document.querySelectorAll<HTMLElement>('.mark')];
  expect(marks.map((m) => m.classList.contains('paid'))).toEqual([true, false, false]);
});

test('длинный график: точки мельче, чтобы не сливаться', () => {
  const months = Array.from({ length: 36 }, (_, i) => ({
    id: i + 1,
    month: `20${String(27 + Math.floor(i / 12))}-${String((i % 12) + 1).padStart(2, '0')}`,
    amount: 100_000,
    status: 'planned' as const,
    paidDate: null
  }));
  const long = { ...debt, amount: 3_600_000, paid: 0, paidBp: 0, payments: months } as DebtDto;
  render(DebtsPanel, { props: { debts: [long] } });
  const marks = [...document.querySelectorAll<HTMLElement>('.mark')];
  expect(marks).toHaveLength(36);
  expect(marks.every((m) => m.classList.contains('small'))).toBe(true);
});
