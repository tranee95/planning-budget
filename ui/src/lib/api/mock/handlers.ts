import type { AppError, Prefs, PrefsPatch, VaultStatusDto } from '../bindings';
import { dashboardHandlers } from './dashboards';
import {
  budgetHandlers,
  mockAllSavingsCategories,
  mockDebtExpenses,
  mockSavingsCategories,
  mockSavingsFacts,
  mockSettings,
  mockTransactionById
} from './budget';
import { createSavingsHandlers } from './savings';
import { createDebtHandlers } from './debts';

/**
 * Обработчики моков IPC: один источник для dev:mock, unit, e2e и ui-shot.
 * Логика сейфа здесь упрощена и повторяет только наблюдаемое поведение бэкенда:
 * неверный пароль → WrongPassword, после третьей подряд — задержка.
 */

const MOCK_PASSWORD_REJECTED = 'wrong-password';
const MOCK_RECOVERY_CODE = 'K7QM-2XPA-ZTRB-4HNW-6DVC-ESJF-3Q';
const MOCK_RETRY_MS = 3000;

// ?vault=new — хранилища нет; ?vault=open — сразу разблокировано (для скриншотов и ручной проверки).
const vaultParam = new URLSearchParams(globalThis.location.search).get('vault');
// Знакомство в моке выключено, чтобы не перекрывать экраны в e2e и скриншотах: ?intro=1 включает.
const introParam = new URLSearchParams(globalThis.location.search).get('intro');
const updateParam = new URLSearchParams(globalThis.location.search).get('update');

const vault = {
  exists: vaultParam !== 'new',
  locked: vaultParam !== 'open',
  failed: 0,
  retryUntil: 0,
  migrationFailed: new URLSearchParams(globalThis.location.search).get('migration') === 'failed',
  migrationRetryFails: false
};

/** Возвращает мок сейфа в исходное состояние: хранилище есть, закрыто, задержки нет (для тестов). */
export function resetMockVault(exists = true): void {
  vault.exists = exists;
  vault.locked = true;
  vault.failed = 0;
  vault.retryUntil = 0;
  vault.migrationFailed = false;
  vault.migrationRetryFails = false;
}

/** Перенос данных из прежней папки не удался; `retryFails` — повтор тоже закончится ошибкой. */
export function failMockMigration(retryFails = false): void {
  vault.migrationFailed = true;
  vault.migrationRetryFails = retryFails;
}

let prefs: Prefs = {
  theme: 'system',
  locale: 'ru-RU',
  uiScale: 100,
  reducedMotion: 'system',
  autolockMinutes: 5,
  introDone: introParam !== '1',
  checkUpdates: true,
  lastUpdateCheck: null
};

function reject(error: AppError): Promise<never> {
  // IPC отдаёт AppError значением, а не Error: bindings.typedError пробрасывает только Error
  // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
  return Promise.reject(error);
}

function retryAfterMs(): number {
  return Math.max(0, vault.retryUntil - Date.now());
}

function checkPassword(password: string): Promise<null> {
  if (retryAfterMs() > 0) {
    return reject({ code: 'TooManyAttempts', retryAfterMs: retryAfterMs() });
  }
  if (password === MOCK_PASSWORD_REJECTED) {
    vault.failed += 1;
    if (vault.failed >= 3) vault.retryUntil = Date.now() + MOCK_RETRY_MS;
    return reject({ code: 'WrongPassword', retryAfterMs: retryAfterMs() });
  }
  vault.failed = 0;
  return Promise.resolve(null);
}

// Хранилища и резервные копии: простое состояние в памяти (Rust-логика проверена его тестами).
const mockVaults: { id: string; label: string; exists: boolean }[] = [
  { id: 'main', label: 'Основное', exists: true }
];
let mockActiveVault = 'main';
let mockBackupDir: string | null = null;
const mockBackups: { fileName: string; createdAt: string; sizeBytes: number }[] = [
  {
    fileName: 'main-20261112-093000.budgetbak',
    createdAt: '2026-11-12T09:30:00Z',
    sizeBytes: 983_040
  },
  {
    fileName: 'main-20261111-081500.budgetbak',
    createdAt: '2026-11-11T08:15:00Z',
    sizeBytes: 978_944
  }
];

function importMockBackup(password: string, label: string): Promise<null> {
  if (password === MOCK_PASSWORD_REJECTED) {
    return reject({ code: 'WrongPassword', retryAfterMs: 0 });
  }
  const name = label.trim();
  if (name === '') {
    return reject({ code: 'Validation', messageKey: 'errors.label_invalid', field: 'label' });
  }
  const id = `v${String(mockVaults.length)}`;
  mockVaults.push({ id, label: name, exists: true });
  mockActiveVault = id;
  vault.locked = true;
  vault.exists = true;
  return Promise.resolve(null);
}

export const handlers = {
  ...budgetHandlers,
  ...dashboardHandlers,
  ...createDebtHandlers(mockTransactionById, mockDebtExpenses),
  ...createSavingsHandlers(mockSavingsCategories, mockSavingsFacts, mockAllSavingsCategories),
  app_version: () => '0.0.0-mock',

  vault_status: (): VaultStatusDto => ({
    exists: vault.exists,
    locked: vault.locked,
    retryAfterMs: retryAfterMs(),
    migrationFailed: vault.migrationFailed
  }),
  vault_retry_migration: (): VaultStatusDto | Promise<never> => {
    if (vault.migrationRetryFails) {
      return reject({ code: 'Io', messageKey: 'errors.io.migration' });
    }
    vault.migrationFailed = false;
    return {
      exists: vault.exists,
      locked: vault.locked,
      retryAfterMs: retryAfterMs(),
      migrationFailed: false
    };
  },
  vault_create: (args: { password: string }) => {
    if (Array.from(args.password).length < 10) {
      return reject({
        code: 'Validation',
        messageKey: 'errors.vault.password_too_short',
        field: 'password'
      });
    }
    vault.exists = true;
    vault.locked = false;
    return { recoveryCode: MOCK_RECOVERY_CODE };
  },
  vault_unlock: async (args: { password: string }) => {
    await checkPassword(args.password);
    vault.locked = false;
    return null;
  },
  vault_unlock_recovery: (args: { code: string; newPassword: string }) => {
    const normalized = args.code.replace(/[\s-]/g, '').toUpperCase();
    if (normalized !== MOCK_RECOVERY_CODE.replace(/-/g, '')) {
      return reject({
        code: 'Validation',
        messageKey: 'errors.vault.wrong_recovery_code',
        field: 'code'
      });
    }
    vault.locked = false;
    vault.failed = 0;
    vault.retryUntil = 0;
    return null;
  },
  vault_change_password: async (args: { oldPassword: string }) => {
    await checkPassword(args.oldPassword);
    return null;
  },
  vault_rekey: async (args: { password: string }) => {
    await checkPassword(args.password);
    return { recoveryCode: MOCK_RECOVERY_CODE };
  },
  vault_lock: () => {
    vault.locked = true;
    return null;
  },
  vault_reset: () => {
    vault.exists = false;
    vault.locked = true;
    return null;
  },
  vault_save_recovery_code: () => ({ saved: true }),
  vaults_list: () => mockVaults.map((v) => ({ ...v, active: v.id === mockActiveVault })),
  vaults_add: (args: { label: string }) => {
    const label = args.label.trim();
    if (label === '')
      return reject({ code: 'Validation', messageKey: 'errors.label_invalid', field: 'label' });
    mockVaults.push({ id: `v${String(mockVaults.length)}`, label, exists: false });
    mockActiveVault = `v${String(mockVaults.length - 1)}`;
    vault.locked = true;
    vault.exists = false;
    return null;
  },
  vaults_switch: (args: { id: string }) => {
    const target = mockVaults.find((v) => v.id === args.id);
    if (target === undefined) return reject({ code: 'NotFound', entity: 'vault', id: 0 });
    mockActiveVault = target.id;
    vault.locked = true;
    vault.exists = target.exists;
    return null;
  },
  vaults_rename: (args: { id: string; label: string }) => {
    const target = mockVaults.find((v) => v.id === args.id && v.id !== 'main');
    if (target === undefined) return reject({ code: 'NotFound', entity: 'vault', id: 0 });
    target.label = args.label.trim();
    return null;
  },
  vaults_remove: (args: { id: string }) => {
    const at = mockVaults.findIndex((v) => v.id === args.id);
    const target = mockVaults[at];
    if (target === undefined || target.exists || target.id === mockActiveVault) {
      return reject({ code: 'Conflict', messageKey: 'errors.vault.remove_denied' });
    }
    mockVaults.splice(at, 1);
    return null;
  },
  backup_status: () => ({
    dir: mockBackupDir ?? 'planning-budget/backups',
    dirIsDefault: mockBackupDir === null,
    items: mockBackups.filter((b) => b.fileName.startsWith(`${mockActiveVault}-`))
  }),
  backup_create: () => {
    const now = new Date();
    const stamp = now.toISOString().replace(/[-:]/g, '').replace('T', '-').slice(0, 15);
    const item = {
      fileName: `${mockActiveVault}-${stamp}.budgetbak`,
      createdAt: now.toISOString().slice(0, 19) + 'Z',
      sizeBytes: 1_048_576
    };
    mockBackups.unshift(item);
    mockBackups.splice(7);
    return item;
  },
  backup_pick_dir: () => {
    mockBackupDir = 'D:/Backups/Budget';
    return true;
  },
  backup_reset_dir: () => {
    mockBackupDir = null;
    return null;
  },
  backup_import_named: (args: { fileName: string; password: string; label: string }) =>
    importMockBackup(args.password, args.label),
  backup_import_pick: (args: { password: string; label: string }) => {
    return importMockBackup(args.password, args.label).then(() => true);
  },
  activity_ping: () => null,
  client_error_log: () => null,

  // как в Rust: копия порога автоблокировки для экрана входа всегда равна настройке
  prefs_get: () => ({ ...prefs, autolockMinutes: mockSettings().autolockMinutes }),
  // В браузере тему ОС отдаёт media-запрос (в окне Tauri её сообщает Rust).
  system_dark: () => globalThis.matchMedia('(prefers-color-scheme: dark)').matches,
  prefs_set: (args: { patch: PrefsPatch }) => {
    const { theme, locale, uiScale, reducedMotion, introDone, checkUpdates } = args.patch;
    prefs = {
      theme: theme ?? prefs.theme,
      locale: locale ?? prefs.locale,
      uiScale: uiScale ?? prefs.uiScale,
      reducedMotion: reducedMotion ?? prefs.reducedMotion,
      autolockMinutes: mockSettings().autolockMinutes,
      introDone: introDone ?? prefs.introDone,
      checkUpdates: checkUpdates ?? prefs.checkUpdates,
      lastUpdateCheck: prefs.lastUpdateCheck
    };
    return prefs;
  },
  // ?update=1 — в манифесте есть новая версия; ?update=fail — проверка не удалась.
  update_check: (args: { manual: boolean }) => {
    const current = '0.6.16';
    if (!args.manual && !prefs.checkUpdates)
      return { state: 'disabled', currentVersion: current, version: null, notes: null };
    if (updateParam === '1') {
      return {
        state: 'available',
        currentVersion: current,
        version: '0.7.0',
        notes:
          '— Новый конструктор графиков с превью\n— Свой выбор значений вместо системных списков\n— Исправления в расчёте накоплений'
      };
    }
    return {
      state: updateParam === 'fail' ? 'failed' : 'upToDate',
      currentVersion: current,
      version: null,
      notes: null
    };
  },
  update_install: () => null
} satisfies Record<string, (args: never) => unknown>;
