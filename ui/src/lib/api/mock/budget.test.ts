import { beforeEach, expect, test } from 'vitest';
import { budgetHandlers, resetMockBudget } from './budget';

beforeEach(() => {
  resetMockBudget();
});

// Формулы мока повторяют core: сверка с границами из Rust.
test('сводка месяца: «на неделю» — остаток ÷ weeksPerMonth, коридор и добавки целочисленные', () => {
  const { summary } = budgetHandlers.summary_month({ month: '2026-09' });
  expect(summary.remaining).toBe(summary.income - summary.expenses - summary.savings);
  expect(summary.perWeek).toBe(Math.round(summary.remaining / 4));
  const needed = Math.ceil((summary.income * 1300) / 10_000) - summary.savings;
  expect(summary.topUpToMin).toBe(Math.max(0, needed));
  const empty = budgetHandlers.summary_month({ month: '2030-01' }).summary;
  expect(empty.corridor).toBe('noIncome');
  expect(empty.topUpToNorm).toBe(0);
});

test('уровень лимита: меньше 90 % — ok, от 90 % до 100 % включительно — warn, выше 100 % — over, нулевой факт — ok', () => {
  const { limits } = budgetHandlers.summary_month({ month: '2026-09' });
  for (const r of limits) {
    if (r.limit === null || r.level === null) continue;
    const expected =
      r.fact === 0 ? 'ok' : r.fact > r.limit ? 'over' : r.fact * 100 < r.limit * 90 ? 'ok' : 'warn';
    expect(r.level).toBe(expected);
  }
});

test('итоги лимитов: остаток — лимиты минус расходы, сбережения в сумму не входят', () => {
  const o = budgetHandlers.summary_month({ month: '2026-09' });
  expect(o.limitsRemaining).toBe(o.limitsTotal - o.summary.expenses);
  expect(o.spentVsLimits).toBe(o.limitsTotal === 0 ? null : o.summary.expenses / o.limitsTotal);
  expect(o.limits.find((r) => r.planRateBp !== null)?.level).toBeNull();
});

test('автоперенос плана: пустой месяц получает план последнего месяца с данными, один раз', () => {
  const created = budgetHandlers.plan_carry_forward({ month: '2027-03' });
  expect(created).toBeGreaterThan(0);
  const plan = budgetHandlers.plan_month({ month: '2027-03' });
  expect(plan.planExpenses).toBeGreaterThan(0);
  expect(budgetHandlers.plan_carry_forward({ month: '2027-03' })).toBe(0);
});

test('автоперенос плана: месяц с записями и месяц до первых данных не заполняются', () => {
  expect(budgetHandlers.plan_carry_forward({ month: '2026-09' })).toBe(0);
  expect(budgetHandlers.plan_carry_forward({ month: '2000-01' })).toBe(0);
});

test('ряд графика: 1, 3 и 6 месяцев заканчиваются выбранным', () => {
  for (const [range, len] of [
    ['1m', 1],
    ['3m', 3],
    ['6m', 6]
  ] as const) {
    const months = budgetHandlers.summary_series({ month: '2026-09', range });
    expect(months.length).toBe(len);
    expect(months.at(-1)?.month).toBe('2026-09');
  }
});

test('строка плана: «Разница» — факт без плановых записей минус план', () => {
  for (const r of budgetHandlers.plan_month({ month: '2026-09' }).rows) {
    expect(r.actualDeviation).toBe(r.actual - r.plan);
  }
});

test('«Свободный остаток по факту»: без записей со статусом «План»', () => {
  const sep = budgetHandlers.summary_month({ month: '2026-09' }).summary;
  const planned = sep.byStatus.planned;
  expect(sep.freeActual).toBe(sep.free + planned);
  const plan = budgetHandlers.plan_month({ month: '2026-09' });
  // «Отложено» не включает плановые записи: те же правила, что на «Сбережениях».
  expect(plan.saved).toBeLessThanOrEqual(sep.savings);
});
