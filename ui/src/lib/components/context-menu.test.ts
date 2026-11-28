import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import ContextMenu from './ContextMenu.svelte';
import type { MenuItem } from './menu';

const items: MenuItem[] = [
  { id: 'edit', label: 'Изменить' },
  { id: 'paid', label: 'Оплачено', checked: true, separator: true },
  { id: 'off', label: 'Недоступно', disabled: true },
  { id: 'delete', label: 'Удалить', danger: true }
];

function open(): { onselect: ReturnType<typeof vi.fn>; onclose: ReturnType<typeof vi.fn> } {
  const onselect = vi.fn();
  const onclose = vi.fn();
  render(ContextMenu, { items, x: 10, y: 10, label: 'Действия', onselect, onclose });
  return { onselect, onclose };
}

describe('ContextMenu', () => {
  it('рисует пункты с ролями и отметкой', () => {
    open();
    expect(screen.getByRole('menu', { name: 'Действия' })).toBeTruthy();
    expect(screen.getByRole('menuitem', { name: 'Изменить' })).toBeTruthy();
    expect(
      screen.getByRole('menuitemradio', { name: /Оплачено/ }).getAttribute('aria-checked')
    ).toBe('true');
  });

  it('выбор пункта сообщает id и закрывает меню', async () => {
    const { onselect, onclose } = open();
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Удалить' }));
    expect(onselect).toHaveBeenCalledWith('delete');
    expect(onclose).toHaveBeenCalled();
  });

  it('недоступный пункт не выбирается', async () => {
    const { onselect } = open();
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Недоступно' }));
    expect(onselect).not.toHaveBeenCalled();
  });

  describe('возврат фокуса туда, откуда открыли меню, пока меню ещё в DOM (#347)', () => {
    let opener: HTMLButtonElement;

    function openFromButton(): ReturnType<typeof open> {
      opener = document.body.appendChild(document.createElement('button'));
      opener.focus();
      const handlers = open();
      expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: 'Изменить' }));
      return handlers;
    }

    afterEach(() => {
      opener.remove();
    });

    it('Esc закрывает меню без выбора', async () => {
      const { onselect, onclose } = openFromButton();
      await fireEvent.keyDown(screen.getByRole('menuitem', { name: 'Изменить' }), {
        key: 'Escape'
      });
      expect(document.activeElement).toBe(opener);
      expect(onclose).toHaveBeenCalled();
      expect(onselect).not.toHaveBeenCalled();
    });

    it('Tab закрывает меню и не гасится: браузер переводит фокус дальше от кнопки', async () => {
      const { onclose } = openFromButton();
      const notCancelled = await fireEvent.keyDown(
        screen.getByRole('menuitem', { name: 'Изменить' }),
        { key: 'Tab' }
      );
      expect(notCancelled).toBe(true);
      expect(document.activeElement).toBe(opener);
      expect(onclose).toHaveBeenCalled();
    });

    it('выбор пункта возвращает фокус до действия, чтобы действие могло увести его', async () => {
      const { onselect, onclose } = openFromButton();
      let focusedOnSelect: Element | null = null;
      onselect.mockImplementation(() => {
        focusedOnSelect = document.activeElement;
      });
      await fireEvent.click(screen.getByRole('menuitem', { name: 'Удалить' }));
      expect(focusedOnSelect).toBe(opener);
      expect(onclose).toHaveBeenCalled();
    });

    it('нажатие вне меню закрывает его', async () => {
      const { onclose } = openFromButton();
      await fireEvent.pointerDown(document.body);
      expect(document.activeElement).toBe(opener);
      expect(onclose).toHaveBeenCalled();
    });
  });
});
