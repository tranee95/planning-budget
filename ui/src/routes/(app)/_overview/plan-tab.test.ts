import { render, screen, within } from '@testing-library/svelte';
import { expect, test } from 'vitest';
import type {
  CategoryDto,
  LimitRowDto,
  MonthPlanDto,
  PlanRowDto,
  StatusAmountsDto
} from '$lib/api/bindings';
import PlanTab from './PlanTab.svelte';

const plan = {
  month: '2026-11',
  locked: true,
  income: 10_000_000,
  planExpenses: 3_000_000,
  planSavings: 0,
  planRepayments: 0,
  unallocated: 7_000_000,
  balance: 'unallocated',
  rows: [],
  repayments: [],
  unplanned: 0,
  borrowed: 0,
  saved: 0
} as unknown as MonthPlanDto;

const byStatus: StatusAmountsDto = {
  paid: 0,
  debt: 0,
  unplanned: 0,
  planned: 0,
  total: 0,
  shareBp: { paid: 0, debt: 0, unplanned: 0, planned: 0 }
};

const food = { id: 1, name: 'Продукты', kind: 'mandatory' } as CategoryDto;
const row: PlanRowDto = {
  categoryId: 1,
  plan: 3_000_000,
  fact: 3_600_000,
  actual: 3_200_000,
  deviation: 600_000,
  actualDeviation: 200_000
};
const limit = {
  categoryId: 1,
  limit: 3_000_000,
  remaining: -600_000,
  level: 'over'
} as LimitRowDto;

const props = { plan, byStatus, busy: false, onrepay: () => undefined };

function cells(name: RegExp): string[] {
  return within(screen.getByRole('row', { name }))
    .getAllByRole('cell')
    .map((c) => c.textContent.replace(/\s/g, ' ').trim());
}

test('колонки вкладки «План на месяц»: статья, план, факт, лимит, сверх лимита, разница', () => {
  render(PlanTab, { props: { ...props, lines: [{ category: food, row, limit }] } });
  const headers = screen.getAllByRole('columnheader').map((h) => h.textContent.trim());
  expect(headers).toEqual([
    'Статья',
    'Запланировано',
    'Фактически',
    'Лимит',
    'Сверх лимита',
    'Разница'
  ]);
  expect(cells(/Продукты/)).toEqual([
    expect.stringMatching(/^30 000/),
    expect.stringMatching(/^32 000/),
    expect.stringMatching(/^30 000/),
    expect.stringMatching(/^\+6 000/),
    expect.stringMatching(/^\+2 000/)
  ]);
});

test('без лимита и без превышения вместо сумм — прочерк', () => {
  const calm: PlanRowDto = { ...row, actual: 1_000_000, actualDeviation: -2_000_000 };
  render(PlanTab, { props: { ...props, lines: [{ category: food, row: calm, limit: null }] } });
  const [, , lim, over, diff] = cells(/Продукты/);
  expect([lim, over]).toEqual(['—', '—']);
  expect(diff).toMatch(/^−20 000 ₽$/);
});

test('«Отложено» — только оплаченное, запланированное — «из плана» (UX-10)', () => {
  const saving = { ...plan, planSavings: 2_124_951, saved: 0 };
  render(PlanTab, { props: { ...props, plan: saving, lines: [] } });
  expect(screen.getByText(/^из плана 21 250 ₽$/)).toBeTruthy();
});

test('у сбережений превышение «лимита» не перерасход: прочерк, а не красная сумма', () => {
  const savings = { id: 2, name: 'Подушка', kind: 'savings' } as CategoryDto;
  const saved: PlanRowDto = { ...row, categoryId: 2 };
  // Rust не задаёт уровень сбережениям (level = null), хотя остаток лимита отрицательный.
  const savingLimit = {
    categoryId: 2,
    limit: 1_000_000,
    remaining: -500_000,
    level: null
  } as LimitRowDto;
  render(PlanTab, {
    props: { ...props, lines: [{ category: savings, row: saved, limit: savingLimit }] }
  });
  expect(cells(/Подушка/)[3]).toBe('—');
});

test('пустой месяц: без ряда нулей — нет итогов плана и полосы статусов, таблица с подсказкой', () => {
  const empty = {
    ...plan,
    balance: 'empty',
    locked: false,
    planExpenses: 0,
    income: 0
  } as MonthPlanDto;
  const { container } = render(PlanTab, { props: { ...props, plan: empty, lines: [] } });
  expect(screen.queryByText('План трат')).toBeNull();
  expect(container.querySelector('.strip')).toBeNull();
  expect(screen.getByText('План пока пуст.')).toBeTruthy();
});
