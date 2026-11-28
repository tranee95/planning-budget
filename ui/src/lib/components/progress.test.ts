import { render } from '@testing-library/svelte';
import { expect, test } from 'vitest';
import Progress from './Progress.svelte';

function levelOf(props: { value: number; planned?: number; level?: 'ok' | 'warn' | 'over' }) {
  const { container } = render(Progress, { props: { label: 'Лимит', ...props } });
  const bar = container.querySelector('.progress');
  return ['ok', 'warn', 'over'].find((l) => bar?.classList.contains(l));
}

// ровно 100 % лимита — предупреждение (жёлтый), красный — только выше.
test('без уровня из Rust: 100 % — warn, выше — over, с допуском на сумму долей f64', () => {
  expect(levelOf({ value: 0.89 })).toBe('ok');
  expect(levelOf({ value: 0.9 })).toBe('warn');
  expect(levelOf({ value: 1 })).toBe('warn');
  // 0.6 + 0.4 в f64 = 1.0000000000000002: это всё ещё ровно лимит.
  expect(levelOf({ value: 0.6, planned: 0.4 })).toBe('warn');
  expect(levelOf({ value: 1.01 })).toBe('over');
});

test('уровень из Rust важнее доли', () => {
  expect(levelOf({ value: 1, level: 'over' })).toBe('over');
  expect(levelOf({ value: 1.2, level: 'warn' })).toBe('warn');
});
