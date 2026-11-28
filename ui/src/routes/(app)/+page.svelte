<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { Button, CorridorBar, EmptyState, Kpi, Skeleton, Tabs } from '$lib/components';
  import { FORMULAS } from '$lib/formulas';
  import { month } from '$lib/stores/month.svelte';
  import { onboarding } from '$lib/stores/onboarding.svelte';
  import DebtsPanel from './_overview/DebtsPanel.svelte';
  import LimitsList from './_overview/LimitsList.svelte';
  import MonthsChart from './_overview/MonthsChart.svelte';
  import PlanBar from './_overview/PlanBar.svelte';
  import PlanStart from './_overview/PlanStart.svelte';
  import PlanTab from './_overview/PlanTab.svelte';
  import { OverviewVm, setOverviewVm, type ChartRange, type OverviewTab } from './overview.svelte';

  const vm = new OverviewVm();
  setOverviewVm(vm);

  $effect(() => {
    const current = month.current;
    // load читает стор категорий: без untrack эффект перезапускался бы после его загрузки.
    untrack(() => {
      void vm.load(current);
    });
  });

  onMount(() => vm.connect());

  const tabs = [
    { value: 'overview', label: 'Обзор' },
    { value: 'plan', label: 'План на месяц' }
  ] as const;

  const summary = $derived(vm.summary);
  const delta = $derived(vm.overview?.expensesDeltaPercent ?? null);
  /** Пустой месяц: вместо полосы «Не распределено» — призыв составить план. */
  const nothingYet = $derived(vm.plan !== null && vm.plan.balance === 'empty' && !vm.plan.locked);
</script>

<svelte:head>
  <title>Planning Budget — обзор</title>
</svelte:head>

<div class="screen">
  <p class="subtitle">{vm.subtitle}</p>

  {#if vm.error}
    <EmptyState title="Не удалось загрузить обзор" hint={vm.error}>
      {#snippet actions()}
        <Button
          variant="secondary"
          onclick={() => {
            void vm.load(month.current);
          }}>Повторить</Button
        >
      {/snippet}
    </EmptyState>
  {:else if summary === null}
    <div class="kpis">
      {#each [0, 1, 2, 3, 4] as i (i)}<Skeleton height="112px" />{/each}
    </div>
  {:else}
    <div class="kpis" class:quiet={vm.emptyMonth}>
      <div class="card">
        <Kpi label="Доход" amount={summary.income} hint={vm.incomeHint} formula={FORMULAS.income} />
      </div>
      <div class="card">
        <Kpi label="Расходы" amount={summary.expenses} formula={FORMULAS.expenses}>
          {#if delta !== null}
            <span class="hint">
              <span class="delta {vm.expensesTone}"
                >{delta > 0 ? '+' : delta < 0 ? '−' : ''}{Math.abs(delta)}%</span
              >
              к среднему за год
            </span>
          {/if}
        </Kpi>
      </div>
      <div class="card">
        <Kpi label="Сбережения" amount={summary.savings} formula={FORMULAS.savings}>
          {#if vm.settings !== null && summary.savingsRateBp !== null}
            <CorridorBar
              value={summary.savingsRateBp}
              min={vm.settings.savingsMinBp}
              max={vm.settings.savingsMaxBp}
            />
          {/if}
          <span class="hint">{vm.savingsHint}</span>
        </Kpi>
      </div>
      <div class="card" class:negative={summary.remaining < 0}>
        <Kpi
          label="Остаток"
          amount={summary.remaining}
          hint={vm.remainingHint}
          formula={FORMULAS.remaining}
        />
      </div>
      <div class="card" class:negative={summary.perWeek < 0}>
        <Kpi
          label="На неделю"
          amount={summary.perWeek}
          hint={vm.perWeekHint}
          formula={FORMULAS.perWeek}
        />
      </div>
    </div>

    {#if vm.plan !== null}
      {#if nothingYet}
        <PlanStart
          month={month.current}
          busy={vm.planBusy}
          canCopy={vm.canCopyPlan}
          oncopy={() => void vm.copyPlan()}
          onstart={() => {
            onboarding.openWizard();
          }}
        />
      {:else}
        <PlanBar
          plan={vm.plan}
          busy={vm.planBusy}
          canCopy={vm.canCopyPlan}
          onlock={() => void vm.lockPlan()}
          onunlock={() => void vm.unlockPlan()}
          oncopy={() => void vm.copyPlan()}
        />
      {/if}
    {/if}

    <Tabs
      {tabs}
      value={vm.tab}
      label="Разделы обзора"
      idPrefix="overview"
      onchange={(tab: OverviewTab) => {
        vm.tab = tab;
      }}
    />

    <div role="tabpanel" id="overview-panel" aria-labelledby="overview-tab-{vm.tab}" tabindex="-1">
      {#if vm.tab === 'plan' && vm.plan !== null}
        <PlanTab
          plan={vm.plan}
          lines={vm.planLines}
          byStatus={summary.byStatus}
          busy={vm.planBusy}
          onrepay={(id: number, paid: boolean) => void vm.payRepayment(id, paid)}
        />
      {:else}
        <div class="panel">
          <div class="main">
            <MonthsChart
              months={vm.series}
              range={vm.range}
              year={vm.year?.year ?? Number(month.current.slice(0, 4))}
              onrange={(range: ChartRange) => {
                void vm.setRange(range);
              }}
            />
            <LimitsList lines={vm.limitLines} />
          </div>
          {#if vm.debts.length > 0}
            <DebtsPanel debts={vm.debts} />
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .screen {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .subtitle {
    margin: 0;
    color: var(--muted);
    font-size: var(--fs-13);
  }
  .kpis {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: var(--sp-4);
  }
  /* Пять карточек без «сироты» в последнем ряду: 3 + 2, на узкой ширине 2 + 2 + 1. */
  @container (max-width: 880px) {
    .kpis {
      grid-template-columns: repeat(6, minmax(0, 1fr));
    }
    .kpis > :nth-child(-n + 3) {
      grid-column: span 2;
    }
    .kpis > :nth-child(n + 4) {
      grid-column: span 3;
    }
  }
  @container (max-width: 520px) {
    .kpis {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .kpis > * {
      grid-column: span 1;
    }
    .kpis > :last-child {
      grid-column: 1 / -1;
    }
  }
  .card {
    padding: var(--sp-5);
    border: 1px solid var(--line);
    border-radius: var(--r-lg);
    background: var(--surface);
    box-shadow: var(--shadow);
  }
  .card :global(.kpi) {
    gap: var(--sp-2);
  }
  .hint {
    color: var(--muted);
    font-size: var(--fs-12);
  }
  .delta {
    font-weight: var(--fw-semibold);
  }
  .delta.bad {
    color: var(--unpl);
  }
  .delta.good {
    color: var(--paid);
  }
  .delta.neutral {
    color: var(--muted);
  }
  .negative :global(.value) {
    color: var(--unpl);
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  .main {
    display: grid;
    grid-template-columns: minmax(0, 1.45fr) minmax(0, 1fr);
    gap: var(--sp-4);
    /* карточки нижнего ряда одной высоты: лимиты не обрываются на полпути */
    align-items: stretch;
  }
  @media (max-width: 1100px) {
    .main {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  /* Пустой месяц: цифры серые (не через opacity: контраст остаётся ≥ 4.5:1), главное — призыв составить план выше */
  .kpis.quiet :global(.value) {
    color: var(--muted);
  }
</style>
