<script lang="ts">
  import { resolve } from '$app/paths';
  import type { DebtDto } from '$lib/api/bindings';
  import { Card } from '$lib/components';
  import { formatMoney, formatMonth } from '$lib/format';
  import { FORMULAS } from '$lib/formulas';

  let { debts }: { debts: readonly DebtDto[] } = $props();

  /**
   * Точки графика на полосе: каждая стоит там, куда дойдёт полоса после этого платежа.
   * Доли — только геометрия отрисовки; суммы и «внесено» приходят из Rust.
   */
  function marks(debt: DebtDto): { id: number; at: number; paid: boolean; title: string }[] {
    let reached = 0;
    return debt.payments.map((p) => {
      reached += p.amount;
      return {
        id: p.id,
        at: Math.min(reached / debt.amount, 1) * 100,
        // Сравнение копеек целиком: точка закрашена, если внесённое дошло до неё (как полоса).
        paid: reached <= debt.paid,
        title: `${formatMonth(p.month)}: ${formatMoney(p.amount)} · ${p.status === 'paid' ? 'оплачено' : 'запланировано'}`
      };
    });
  }
</script>

<Card title="Долги" formula={FORMULAS.debtsOverview}>
  {#snippet actions()}
    <a href={resolve('/debts')}>Все долги →</a>
  {/snippet}
  <ul>
    {#each debts as debt (debt.id)}
      <li>
        <div class="head">
          <span class="name">{debt.lender}</span>
          <span class="num amount">
            внесено {formatMoney(debt.paid)} <span class="of">из {formatMoney(debt.amount)}</span>
          </span>
        </div>
        <div
          class="track"
          role="progressbar"
          aria-label="{debt.lender}: внесено"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={Math.round(debt.paidBp / 100)}
        >
          <span class="fill" style:transform="scaleX({debt.paidBp / 10_000})"></span>
          {#each marks(debt) as m (m.id)}
            <!-- больше 12 платежей — точки 6 px: на полосе 320 px они не сливаются -->
            <span
              class="mark"
              class:paid={m.paid}
              class:small={debt.payments.length > 12}
              style:left="{m.at}%"
              title={m.title}
            ></span>
          {/each}
        </div>
        <div class="foot">
          <span>осталось <b class="num">{formatMoney(debt.remaining)}</b></span>
          {#if debt.nextPayment}
            <span>
              следующий платёж: {formatMonth(debt.nextPayment.month)} ·
              <b class="num">{formatMoney(debt.nextPayment.amount)}</b>
            </span>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
</Card>

<style>
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: var(--sp-5) var(--sp-6);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    font-size: var(--fs-13);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-weight: var(--fw-medium);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .amount,
  .of {
    color: var(--muted);
  }
  /* Полоса выше обычной: на ней лежат точки платежей (≥ 10 px, чтобы их было видно и наводить). */
  .track {
    position: relative;
    height: 10px;
    margin-block: var(--sp-1);
    border-radius: var(--r-full);
    background: var(--line-2);
  }
  .fill {
    position: absolute;
    inset: 0;
    border-radius: var(--r-full);
    background: var(--paid-bar);
    transform-origin: left;
    transition: transform var(--dur-slow) var(--ease-out);
  }
  .mark {
    position: absolute;
    top: 50%;
    width: 10px;
    height: 10px;
    border: 2px solid var(--muted);
    border-radius: var(--r-full);
    background: var(--surface);
    transform: translate(-50%, -50%);
  }
  .mark.small {
    width: 6px;
    height: 6px;
    border-width: 1px;
  }
  .mark.paid {
    border-color: var(--surface);
    background: var(--paid);
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--sp-1) var(--sp-4);
    color: var(--muted);
    font-size: var(--fs-12);
  }
  .foot b {
    color: var(--text);
    font-weight: var(--fw-semibold);
  }
  a {
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    color: var(--accent);
    font-size: var(--fs-13);
    font-weight: var(--fw-medium);
  }
  @media (prefers-reduced-motion: reduce) {
    .fill {
      transition: none;
    }
  }
</style>
