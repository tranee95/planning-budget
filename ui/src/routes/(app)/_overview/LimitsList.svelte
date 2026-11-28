<script lang="ts">
  import { resolve } from '$app/paths';
  import { Card, Progress } from '$lib/components';
  import { formatMoney } from '$lib/format';
  import { FORMULAS } from '$lib/formulas';
  import type { LimitLine } from '../overview.svelte';

  let { lines }: { lines: LimitLine[] } = $props();

  /** Выше лимита, но округлено до 100 % (100,4 %, нулевой лимит) — «>100%»: ровно 100 % — жёлтый. */
  function percentLabel(row: LimitLine['row']): string {
    const pct = row.usagePercent ?? 0;
    return row.level === 'over' && pct <= 100 ? '>100%' : `${String(pct)}%`;
  }
</script>

<Card title="Лимиты месяца" formula={FORMULAS.limits}>
  {#snippet actions()}
    <a href={resolve('/expenses')}>Все категории →</a>
  {/snippet}
  {#if lines.length === 0}
    <p class="empty">Лимиты не заданы. Их можно назначить в разделе «Категории».</p>
  {:else}
    <ul>
      {#each lines as { category, row } (category.id)}
        <li>
          <div class="head">
            <span class="name">{category.name}</span>
            <span class="num amount">
              {formatMoney(row.fact)} <span class="of">/ {formatMoney(row.limit ?? 0)}</span>
            </span>
            <span class="num pct {row.level ?? 'ok'}">{percentLabel(row)}</span>
          </div>
          <Progress
            value={row.usage ?? 0}
            level={row.level}
            label="{category.name}: использование лимита"
          />
        </li>
      {/each}
    </ul>
  {/if}
</Card>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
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
  .amount {
    color: var(--muted);
  }
  .of {
    color: var(--muted);
  }
  .pct {
    width: 44px;
    font-size: var(--fs-12);
    font-weight: var(--fw-semibold);
    color: var(--muted);
    text-align: right;
  }
  .pct.warn {
    color: var(--debt);
  }
  .pct.over {
    color: var(--unpl);
  }
  .empty {
    margin: 0;
    color: var(--muted);
    font-size: var(--fs-13);
  }
  a {
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    color: var(--accent);
    font-size: var(--fs-13);
    font-weight: var(--fw-medium);
  }
</style>
