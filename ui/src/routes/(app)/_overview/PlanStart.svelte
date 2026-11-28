<script lang="ts">
  import { Button } from '$lib/components';
  import { formatMonthGenitive, formatMonthLower, shiftMonth } from '$lib/format';

  type Props = {
    /** Месяц плана `ГГГГ-ММ`: из него строятся подписи. */
    month: string;
    busy: boolean;
    canCopy: boolean;
    oncopy: () => void;
    /** Открыть мастер: заполнить месяц с нуля. */
    onstart: () => void;
  };

  let { month, busy, canCopy, oncopy, onstart }: Props = $props();

  /** «октябрь» для «Составьте план на октябрь» (винительный совпадает с именительным). */
  const monthName = $derived(formatMonthLower(month).split(' ')[0] ?? '');
  /** «сентября» для «Скопировать план из сентября». */
  const previousName = $derived(formatMonthGenitive(shiftMonth(month, -1)).split(' ')[0] ?? '');
</script>

<!-- Пустой месяц: одно содержательное сообщение вместо ряда нулей. -->
<section class="start" aria-labelledby="plan-start-title">
  <h2 id="plan-start-title">Составьте план на {monthName}</h2>
  <p>
    Внесите доход и распределите его по статьям: «Не распределено» должно дойти до нуля, после этого
    план можно зафиксировать.
  </p>
  <div class="actions">
    {#if canCopy}
      <Button variant="primary" loading={busy} onclick={oncopy}
        >Скопировать план из {previousName}</Button
      >
    {/if}
    <Button variant={canCopy ? 'secondary' : 'primary'} onclick={onstart}>Начать с нуля</Button>
  </div>
</section>

<style>
  .start {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-5);
    border: 1px solid var(--line);
    border-radius: var(--r-lg);
    background: var(--surface);
    box-shadow: var(--shadow);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-17);
    font-weight: var(--fw-semibold);
  }
  p {
    max-width: 56ch;
    margin: 0;
    color: var(--muted);
    font-size: var(--fs-13);
    line-height: var(--lh-body);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
</style>
