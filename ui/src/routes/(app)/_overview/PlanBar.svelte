<script lang="ts">
  import type { MonthPlanDto } from '$lib/api/bindings';
  import { Button, FormulaHint } from '$lib/components';
  import { formatMoney } from '$lib/format';
  import { FORMULAS } from '$lib/formulas';

  type Props = {
    plan: MonthPlanDto;
    busy: boolean;
    /** «Скопировать план» предлагается, пока в месяце нет плановых трат. */
    canCopy: boolean;
    onlock: () => void;
    onunlock: () => void;
    oncopy: () => void;
  };

  let { plan, busy, canCopy, onlock, onunlock, oncopy }: Props = $props();

  /** Подпись под суммой: что делать с нераспределённым. */
  const hint = $derived(
    plan.balance === 'balanced'
      ? 'каждый рубль дохода получил назначение'
      : plan.balance === 'unallocated'
        ? 'доход без назначения'
        : plan.balance === 'over'
          ? 'план больше дохода'
          : 'внесите доход и распределите его'
  );
</script>

<!-- Итог плана и его действия: одна полоса над вкладками, видна и на «Обзоре», и на «Плане на месяц». -->
<div class="bar">
  <div class="unallocated state-{plan.balance}" aria-live="polite">
    <span class="label">
      Не распределено
      <FormulaHint label="Не распределено" lines={FORMULAS.unallocated.lines} />
    </span>
    <span class="value num">{formatMoney(plan.unallocated)}</span>
    <span class="hint">{hint}</span>
  </div>
  <div class="actions">
    {#if plan.locked}
      <span class="locked">План зафиксирован</span>
      <Button variant="ghost" size="sm" loading={busy} onclick={onunlock}>Разблокировать</Button>
    {:else}
      {#if canCopy}
        <Button variant="secondary" size="sm" loading={busy} onclick={oncopy}>
          Скопировать план из прошлого месяца
        </Button>
      {/if}
      <Button variant="primary" size="sm" loading={busy} onclick={onlock}>Зафиксировать план</Button
      >
    {/if}
  </div>
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--sp-3) var(--sp-5);
    padding: var(--sp-3) var(--sp-5);
    border: 1px solid var(--line);
    border-radius: var(--r-lg);
    background: var(--surface);
    box-shadow: var(--shadow);
  }
  .unallocated {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-3);
    min-width: 0;
  }
  .label {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--muted);
    font-size: var(--fs-13);
  }
  .value {
    font-size: var(--fs-17);
    font-weight: var(--fw-semibold);
  }
  .hint {
    color: var(--muted);
    font-size: var(--fs-12);
  }
  .state-balanced .value {
    color: var(--paid);
  }
  .state-unallocated .value {
    color: var(--debt);
  }
  .state-over .value {
    color: var(--unpl);
  }
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .locked {
    display: inline-flex;
    align-items: center;
    height: 24px;
    padding-inline: var(--sp-3);
    border-radius: var(--r-full);
    background: var(--success-subtle);
    color: var(--success);
    font-size: var(--fs-12);
    font-weight: var(--fw-medium);
  }
</style>
