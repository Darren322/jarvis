import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { BackupCopies, Stats } from '../../src/link/protocol';
import { Dashboard } from '../../src/panels/Dashboard';
import { allValues, meterFillOf } from './dashboardQueries';
import { FakeResizeObserver } from './ring/fakes';

const READING: Stats = {
  cpuPercent: 12.5,
  temperatureC: 55.3,
  ramUsedBytes: 2_469_606_195,
  ramTotalBytes: 8_464_105_472,
  storage: { availableBytes: 207_517_036_544, totalBytes: 251_416_899_584 },
  llama: 'up',
  bge: 'down',
  backup: null,
  disk: null,
};

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  container = document.createElement('div');
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

async function show(reading: Stats | null): Promise<Record<string, string>> {
  await act(async () => root.render(<Dashboard reading={reading} />));
  return allValues(container);
}

test('CPU, temperature, RAM, storage, llama and BGE all render from a reading', async () => {
  expect(await show(READING)).toEqual({
    CPU: '13%',
    Temperature: '55°C',
    Memory: '2.3 / 7.9 GB',
    Storage: '44 / 251 GB',
    llama: 'Up',
    BGE: 'Down',
  });
});

test('a missing temperature shows "Unavailable", never 0', async () => {
  const values = await show({ ...READING, temperatureC: null });
  expect(values.Temperature).toBe('Unavailable');
});

test('a missing storage shows "Unavailable", never 0', async () => {
  const values = await show({ ...READING, storage: null });
  expect(values.Storage).toBe('Unavailable');
});

test('before the first reading every value shows the waiting mark, never 0 or "Unavailable"', async () => {
  const values = await show(null);
  expect(values).toEqual({ CPU: '—', Temperature: '—', Memory: '—', Storage: '—', llama: '—', BGE: '—' });
});

test('the widest values render whole', async () => {
  const values = await show({
    ...READING,
    cpuPercent: 100,
    temperatureC: 99.6,
    ramUsedBytes: READING.ramTotalBytes,
    storage: { availableBytes: 0, totalBytes: 9_999_000_000_000 },
  });
  expect([values.CPU, values.Temperature, values.Memory, values.Storage]).toEqual([
    '100%',
    '100°C',
    '7.9 / 7.9 GB',
    '9999 / 9999 GB',
  ]);
});

test('a service shows its health as a word as well as a marker', async () => {
  await show(READING);
  const services = [...container.querySelectorAll('.dashboard-service')].map((service) => [
    service.className,
    service.querySelector('.dashboard-marker') !== null,
    service.querySelector('dd')?.textContent,
  ]);
  expect(services).toEqual([
    ['dashboard-service dashboard-service-up', true, 'Up'],
    ['dashboard-service dashboard-service-down', true, 'Down'],
  ]);
});

test('each meter fills to its share of the scale, and is empty before the first reading', async () => {
  const fills = () =>
    [...container.querySelectorAll<HTMLElement>('.dashboard-meter > span')].map((fill) =>
      fill.style.getPropertyValue('--fill'),
    );
  await show({
    ...READING,
    cpuPercent: 50,
    temperatureC: 85,
    ramUsedBytes: READING.ramTotalBytes / 4,
    storage: { availableBytes: 750, totalBytes: 1000 },
  });
  expect(fills()).toEqual(['0.5', '1', '0.25', '0.25']);
  await show(null);
  expect(fills()).toEqual(['0', '0', '0', '0']);
});

test.each([
  // [available, total, fill]
  [1000, 1000, '0'],
  [0, 1000, '1'],
  [1001, 1000, '0'],
])('the storage meter for %d available of %d is %s full', async (availableBytes, totalBytes, fill) => {
  await show({ ...READING, storage: { availableBytes, totalBytes } });
  expect(meterFillOf(container, 'Storage')).toBe(fill);
});

test('the storage meter is empty when storage is missing', async () => {
  await show({ ...READING, storage: null });
  expect(meterFillOf(container, 'Storage')).toBe('0');
});

describe('with a backup disk', () => {
  const FINE: BackupCopies = { state: 'fine', last: 'Today, 3:30 AM', copies: 12 };
  const DISK = { availableBytes: 970_662_608_896, totalBytes: 983_349_346_304 };

  /** All that is told of the copies called `name`, as Darren reads it. */
  function told(name: string): readonly string[] {
    const term = [...container.querySelectorAll('dt')].find((each) => each.textContent === name);
    return [...(term?.parentElement?.querySelectorAll('dd') ?? [])].map((each) => (each.textContent ?? '').replaceAll('\u00a0', ' '));
  }

  /** The drawing beside the words of the copies called `name`; `null` for none. */
  function markOf(name: string): string | null {
    const term = [...container.querySelectorAll('dt')].find((each) => each.textContent === name);
    return term?.parentElement?.querySelector('svg path')?.getAttribute('d') ?? null;
  }

  test('the last backup and the USB disk stand beside what was there, and the two disks have their own names', async () => {
    const values = await show({ ...READING, backup: { database: FINE, files: FINE }, disk: DISK });
    expect(values).toEqual({
      CPU: '13%',
      Temperature: '55°C',
      Memory: '2.3 / 7.9 GB',
      "Pi's own disk": '44 / 251 GB',
      'USB disk': '13 / 983 GB',
      "Jarvis's memory": 'Fine',
      'Your files': 'Fine',
      llama: 'Up',
      BGE: 'Down',
    });
    expect(Number(meterFillOf(container, "Pi's own disk"))).toBeCloseTo(0.175, 3);
    expect(Number(meterFillOf(container, 'USB disk'))).toBeCloseTo(0.013, 3);
  });

  test.each<[BackupCopies, readonly string[]]>([
    [FINE, ['Fine', 'Today, 3:30 AM']],
    [{ state: 'old', last: 'Monday 28 December, 3:30 AM', copies: 12 }, ['Too old', 'Monday 28 December, 3:30 AM']],
    [{ state: 'none', copies: 0 }, ['No copy yet']],
    [{ state: 'unreadable' }, ["Can't be read"]],
  ])('copies of %o read %o, for either of the two', async (copies, words) => {
    await show({ ...READING, backup: { database: copies, files: FINE }, disk: DISK });
    expect([told("Jarvis's memory"), told('Your files')]).toEqual([words, ['Fine', 'Today, 3:30 AM']]);
    await show({ ...READING, backup: { database: FINE, files: copies }, disk: DISK });
    expect([told("Jarvis's memory"), told('Your files')]).toEqual([['Fine', 'Today, 3:30 AM'], words]);
  });

  test('each trouble has a mark of its own, and a fine backup has none', async () => {
    const marks: (string | null)[] = [];
    for (const copies of [{ state: 'old', last: 'Monday', copies: 1 }, { state: 'none', copies: 0 }, { state: 'unreadable' }] as const) {
      await show({ ...READING, backup: { database: copies, files: FINE }, disk: DISK });
      marks.push(markOf("Jarvis's memory"));
      expect(markOf('Your files')).toBeNull();
    }
    expect(marks).not.toContain(null);
    expect(new Set(marks).size).toBe(3);
  });

  test('a USB disk that could not be read shows "Unavailable", never 0 and never nothing', async () => {
    const values = await show({ ...READING, backup: { database: { state: 'unreadable' }, files: FINE }, disk: null });
    expect(values['USB disk']).toBe('Unavailable');
    expect(meterFillOf(container, 'USB disk')).toBe('0');
  });

  test('a disk without a backup shows no empty backup', async () => {
    const values = await show({ ...READING, disk: DISK });
    expect(values['USB disk']).toBe('13 / 983 GB');
    expect(container.textContent).not.toContain('backup');
  });
});

test('without a backup disk nothing is said of one', async () => {
  const values = await show(READING);
  expect(Object.keys(values)).toEqual(['CPU', 'Temperature', 'Memory', 'Storage', 'llama', 'BGE']);
  expect(container.textContent).not.toMatch(/backup|disk/i);
});
