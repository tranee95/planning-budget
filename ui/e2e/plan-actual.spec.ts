import { expect, test, type Page } from '@playwright/test';
import { openSeptember } from './september';

// UX-4: после мастера плановые строки не считаются «Фактически»; оплаченная трата считается.
async function planWithFood(page: Page): Promise<void> {
  await page.goto('/?vault=open&intro=1&fresh=1');
  for (let i = 0; i < 4; i++) await page.getByRole('button', { name: 'Далее' }).click();
  await page
    .getByRole('dialog', { name: 'Категории расходов' })
    .getByRole('button', { name: 'Далее' })
    .click();
  await page.getByRole('button', { name: 'Спланировать первый месяц' }).click();
  const wizard = page.getByRole('dialog', { name: /План на .+: Доход/ });
  await wizard.getByLabel('Сумма').fill('100000');
  await wizard.getByRole('button', { name: 'Далее' }).click();
  await page.getByRole('dialog').getByLabel('Продукты', { exact: true }).fill('30000');
  await page.getByRole('button', { name: 'Далее' }).click();
  await page.getByRole('button', { name: 'Далее' }).click();
  await page
    .getByRole('dialog', { name: /: Итог/ })
    .getByRole('button', { name: 'План готов' })
    .click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
}

function foodCells(page: Page) {
  return page.getByRole('row', { name: /Продукты/ }).getByRole('cell');
}

async function openPlanTab(page: Page): Promise<void> {
  await page.getByRole('tab', { name: 'План на месяц' }).click();
}

test('«Фактически» на вкладке «План на месяц»: 0 ₽ после мастера, сумма после оплаты', async ({
  page
}) => {
  await planWithFood(page);
  await openPlanTab(page);

  await expect(page.getByRole('columnheader', { name: 'Фактически' })).toBeVisible();
  await expect(page.getByRole('columnheader', { name: 'Разница' })).toBeVisible();
  await expect(foodCells(page).nth(0)).toHaveText(/^30\s000\s₽/);
  await expect(foodCells(page).nth(1)).toHaveText(/^0\s₽/);
  await expect(foodCells(page).nth(4)).toHaveText(/^−30\s000\s₽/);

  await page.getByRole('link', { name: 'Расходы' }).click();
  await page.getByRole('button', { name: 'Добавить трату в Продукты' }).click();
  await page.getByLabel('Наименование, Продукты').fill('Рынок');
  await page.getByLabel('Сумма, ₽').fill('1200');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('listitem').filter({ hasText: 'Рынок' })).toBeVisible();

  await page.getByRole('link', { name: 'Обзор' }).click();
  await openPlanTab(page);
  await expect(foodCells(page).nth(1)).toHaveText(/^1\s200\s₽/);
  await expect(foodCells(page).nth(4)).toHaveText(/^−28\s800\s₽/);
});

test('KPI «Остаток» и «На неделю» объясняют смысл; «Зафиксировать план» видно на обеих вкладках', async ({
  page
}) => {
  await openSeptember(page);
  await page.getByRole('link', { name: 'Обзор' }).click();
  await expect(page.getByText('можно потратить до конца месяца')).toBeVisible();
  await expect(page.getByText('остаток на 4 недели')).toBeVisible();
  const lock = page.getByRole('button', { name: 'Зафиксировать план' });
  await expect(lock).toBeVisible();
  await openPlanTab(page);
  await expect(lock).toBeVisible();
  await expect(page.getByRole('button', { name: /Не распределено/ })).toBeVisible();
});

test('«Отложено» на вкладке плана — оплаченное, запланированное отдельно («из плана»)', async ({
  page
}) => {
  await openSeptember(page);
  await page.getByRole('link', { name: 'Обзор' }).click();
  await openPlanTab(page);
  await expect(page.getByText(/^из плана [\d\s]+₽$/)).toBeVisible();
});

test('«Разница» сверх плана у трат красная, а не серая', async ({ page }) => {
  await openSeptember(page);
  await page.getByRole('link', { name: 'Обзор' }).click();
  await openPlanTab(page);
  // В моке «Продукты» сентября потрачены сверх плана.
  const diff = foodCells(page).nth(4);
  await expect(diff).toHaveText(/^\+/);
  const [color, unpl] = await diff.evaluate((el) => [
    getComputedStyle(el).color,
    (() => {
      const probe = document.createElement('span');
      probe.style.color = 'var(--unpl)';
      el.appendChild(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return c;
    })()
  ]);
  expect(color).toBe(unpl);
});

test('периоды графика стоят в одну строку на 1440 и 1280', async ({ page }) => {
  for (const width of [1440, 1280]) {
    await page.setViewportSize({ width, height: 900 });
    await openSeptember(page);
    await page.getByRole('link', { name: 'Обзор' }).click();
    const group = page.getByRole('radiogroup', { name: 'Период графика' });
    const radio = group.getByRole('radio', { name: '1 мес', exact: true });
    const [g, r] = [await group.boundingBox(), await radio.boundingBox()];
    expect(g && r && g.height < r.height * 1.8).toBe(true);
  }
});

test('все периоды графика переключаются; на вкладке «Обзор» нет блоков плана', async ({ page }) => {
  await openSeptember(page);
  await page.getByRole('link', { name: 'Обзор' }).click();
  const group = page.getByRole('radiogroup', { name: 'Период графика' });
  for (const name of ['1 мес', '3 мес', '6 мес', '12 мес', '2026', 'Всё']) {
    const radio = group.getByRole('radio', { name, exact: true });
    await radio.click();
    await expect(radio).toHaveAttribute('aria-checked', 'true');
  }
  // Итоги плана, полоса статусов и «Взято в долг» живут только на вкладке «План на месяц».
  await expect(page.locator('.strip')).toHaveCount(0);
  await expect(page.getByText('План трат', { exact: true })).toHaveCount(0);
  await expect(page.getByText('Взято в долг')).toHaveCount(0);
});
