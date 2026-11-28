import { render, screen } from '@testing-library/svelte';
import { expect, test } from 'vitest';
import type { CategoryDto, LimitRowDto } from '$lib/api/bindings';
import LimitsList from './LimitsList.svelte';

const category = (id: number, name: string) => ({ id, name, kind: 'mandatory' }) as CategoryDto;
const row = (categoryId: number, usagePercent: number, level: LimitRowDto['level']) =>
  ({
    categoryId,
    fact: 0,
    limit: 1_000_000,
    usage: usagePercent / 100,
    usagePercent,
    level
  }) as LimitRowDto;

// ровно 100 % — жёлтый «100%»; чуть выше лимита округление дало бы тот же «100%» красным.
test('выше лимита с округлением до 100 % — «>100%», ровно 100 % — «100%»', () => {
  render(LimitsList, {
    props: {
      lines: [
        { category: category(1, 'Ровно'), row: row(1, 100, 'warn') },
        { category: category(2, 'Чуть выше'), row: row(2, 100, 'over') },
        { category: category(3, 'Сильно выше'), row: row(3, 240, 'over') }
      ]
    }
  });
  const pct = (name: string) =>
    screen.getByText(name).parentElement?.querySelector('.pct')?.textContent.trim();
  expect(pct('Ровно')).toBe('100%');
  expect(pct('Чуть выше')).toBe('>100%');
  expect(pct('Сильно выше')).toBe('240%');
});
