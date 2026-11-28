<script lang="ts">
  import { deviationTone } from '$lib/deviation';
  import type { MonthPlanDto, StatusAmountsDto } from '$lib/api/bindings';
  import { Button, Card, Kpi } from '$lib/components';
  import { formatMoney } from '$lib/format';
  import { FORMULAS } from '$lib/formulas';
  import type { PlanLine } from '../overview.svelte';
  import StatusStrip from './StatusStrip.svelte';

  type Props = {
    plan: MonthPlanDto;
    lines: readonly PlanLine[];
    byStatus: StatusAmountsDto;
    busy: boolean;
    /** Отметить погашение долга оплаченным или вернуть в план. */
    onrepay: (paymentId: number, paid: boolean) => void;
  };

  let { plan, lines, byStatus, busy, onrepay }: Props = $props();

  /** План не составлен и не зафиксирован, строк нет: показывать нечего, кроме подсказки в таблице. */
  const empty = $derived(plan.balance === 'empty' && !plan.locked && lines.length === 0);

  const signed = (kopecks: number): string =>
    kopecks > 0 ? `+${formatMoney(kopecks)}` : formatMoney(kopecks);
  /**
   * Перерасход лимита: только при уровне `over` из Rust (у сбережений уровня нет — перевыполнение
   * не перерасход); `remaining` отрицательный и показывается модулем.
   */
  const overLimit = (line: PlanLine): number | null =>
    line.limit?.level === 'over' && line.limit.remaining != null && line.limit.remaining < 0
      ? -line.limit.remaining
      : null;
</script>

<div class="tab">
  <!-- Пустой месяц: итоги и статусы были бы рядом нулей — призыв составить план уже стоит выше. -->
  {#if !empty}
    <div class="totals">
      <div class="card">
        <Kpi label="План трат" amount={plan.planExpenses} formula={FORMULAS.planExpenses} />
      </div>
      <div class="card">
        <Kpi label="План сбережений" amount={plan.planSavings} formula={FORMULAS.planSavings} />
      </div>
      <div class="card">
        <Kpi
          label="План погашений"
          amount={plan.planRepayments}
          formula={FORMULAS.planRepayments}
        />
      </div>
      <div class="card">
        <Kpi
          label="Отложено"
          amount={plan.saved}
          hint="из плана {formatMoney(plan.planSavings)}"
          formula={FORMULAS.planSaved}
        />
      </div>
    </div>

    <StatusStrip {byStatus} />
  {/if}

  <Card title="План на месяц" formula={FORMULAS.planFact}>
    <div class="scroll">
      <table>
        <caption>План и факт по статьям</caption>
        <thead>
          <tr>
            <th scope="col">Статья</th>
            <th scope="col">Запланировано</th>
            <th scope="col">Фактически</th>
            <th scope="col" class="group">Лимит</th>
            <th scope="col">Сверх лимита</th>
            <th scope="col" class="group" title="Фактически − запланировано">Разница</th>
          </tr>
        </thead>
        <tbody>
          {#each lines as line (line.category.id)}
            {@const { category, row, limit } = line}
            {@const over = overLimit(line)}
            {@const tone = deviationTone(category.kind, row.actualDeviation)}
            <tr>
              <th scope="row">{category.name}</th>
              <td class="num">{formatMoney(row.plan)}</td>
              <td class="num">{formatMoney(row.actual)}</td>
              <td class="num group muted">{limit === null ? '—' : formatMoney(limit.limit ?? 0)}</td
              >
              <td class="num" class:over={over !== null}>
                {over === null ? '—' : `+${formatMoney(over)}`}
              </td>
              <td class="num group dev" class:over={tone === 'bad'} class:good={tone === 'good'}
                >{signed(row.actualDeviation)}</td
              >
            </tr>
          {:else}
            <tr><td class="empty" colspan="6">План пока пуст.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  </Card>

  {#if plan.repayments.length > 0}
    <Card title="Погашения долгов в месяце">
      <ul class="repayments">
        {#each plan.repayments as r (r.paymentId)}
          <li>
            <span class="who">{r.lender}</span>
            <span class="num">{formatMoney(r.amount)}</span>
            <Button
              size="sm"
              variant="ghost"
              disabled={busy}
              onclick={() => {
                onrepay(r.paymentId, r.status !== 'paid');
              }}
            >
              {r.status === 'paid' ? 'Оплачено · вернуть' : 'Отметить оплаченным'}
            </Button>
          </li>
        {/each}
      </ul>
    </Card>
  {/if}
</div>

<style>
  .tab {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .totals {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--sp-4);
  }
  @container (max-width: 720px) {
    .totals {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .card {
    padding: var(--sp-4) var(--sp-5);
    border: 1px solid var(--line);
    border-radius: var(--r-lg);
    background: var(--surface);
    box-shadow: var(--shadow);
  }
  .scroll {
    overflow-x: auto;
  }
  table {
    width: 100%;
    min-width: 640px;
    /* ширина колонок не зависит от содержимого: числа стоят на одних местах в любом месяце */
    table-layout: fixed;
    border-collapse: collapse;
    font-size: var(--fs-13);
  }
  caption {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  th,
  td {
    padding: var(--sp-2);
    border-bottom: 1px solid var(--line-2);
    text-align: right;
  }
  thead th {
    color: var(--muted);
    font-size: var(--fs-12);
    font-weight: var(--fw-medium);
  }
  th:first-child {
    width: 24%;
    overflow: hidden;
    font-weight: var(--fw-medium);
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* группы колонок: план/факт, лимит, разница — разделены отступом слева */
  .group {
    padding-left: var(--sp-5);
  }
  .muted {
    color: var(--muted);
  }
  .over {
    color: var(--unpl);
    font-weight: var(--fw-semibold);
  }
  .dev {
    color: var(--muted);
  }
  .dev.good {
    color: var(--paid);
    font-weight: var(--fw-semibold);
  }
  /* после .dev: иначе серый цвет разницы перебивает красный перерасхода */
  .dev.over {
    color: var(--unpl);
  }
  .empty {
    color: var(--muted);
    text-align: left;
  }
  .repayments {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--fs-13);
  }
  .repayments li {
    display: grid;
    grid-template-columns: 1fr auto auto;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--line-2);
  }
</style>
