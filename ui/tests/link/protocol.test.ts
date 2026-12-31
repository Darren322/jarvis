import { describe, expect, test } from 'vitest';
import { encodeFromOrb, parseToOrb } from '../../src/link/protocol';

// Wire examples from the doc comments in crates/orb-protocol/src/lib.rs.
test.each([
  ['{"type":"state","state":"idle"}', { type: 'state', state: 'idle' }],
  ['{"type":"state","state":"listening"}', { type: 'state', state: 'listening' }],
  ['{"type":"state","state":"transcribing"}', { type: 'state', state: 'transcribing' }],
  ['{"type":"state","state":"thinking"}', { type: 'state', state: 'thinking' }],
  ['{"type":"state","state":"speaking"}', { type: 'state', state: 'speaking' }],
  ['{"type":"level","level":0.25,"source":"mic"}', { type: 'level', level: 0.25, source: 'mic' }],
  ['{"type":"level","level":1,"source":"speech"}', { type: 'level', level: 1, source: 'speech' }],
  // Out of range is kept as sent; the display clamps it.
  ['{"type":"level","level":1.01,"source":"mic"}', { type: 'level', level: 1.01, source: 'mic' }],
  [' {"source":"mic","level":0,"type":"level"} ', { type: 'level', level: 0, source: 'mic' }],
])('%s parses', (text, message) => {
  expect(parseToOrb(text)).toEqual(message);
});

test.each([
  'not json',
  '{"type":"State","state":"idle"}',
  '{"type":"state","state":"Idle"}',
  '{"type":"level","level":"0.5","source":"mic"}',
  '{"type":"level","level":0.5,"source":"mic","extra":true}',
  '{"type":"tap"}',
])('%s is ignored', (text) => {
  expect(parseToOrb(text)).toBeNull();
});

test.each([
  [{ type: 'tap' }, '{"type":"tap"}'],
  [{ type: 'open_panel', panel: 'stats' }, '{"type":"open_panel","panel":"stats"}'],
  [{ type: 'open_panel', panel: 'camera' }, '{"type":"open_panel","panel":"camera"}'],
  [{ type: 'open_panel', panel: 'calendar' }, '{"type":"open_panel","panel":"calendar"}'],
  [{ type: 'open_panel', panel: 'calendar_week' }, '{"type":"open_panel","panel":"calendar_week"}'],
  [{ type: 'open_month', month: '2027-01' }, '{"type":"open_month","month":"2027-01"}'],
  [{ type: 'open_panel', panel: 'board' }, '{"type":"open_panel","panel":"board"}'],
  [{ type: 'open_panel', panel: 'activity' }, '{"type":"open_panel","panel":"activity"}'],
  [{ type: 'open_panel', panel: 'memory' }, '{"type":"open_panel","panel":"memory"}'],
  [{ type: 'open_panel', panel: 'alerts' }, '{"type":"open_panel","panel":"alerts"}'],
  [{ type: 'open_panel', panel: 'conversations' }, '{"type":"open_panel","panel":"conversations"}'],
  [{ type: 'open_conversation', id: 41 }, '{"type":"open_conversation","id":41}'],
  [{ type: 'continue_conversation', id: 41 }, '{"type":"continue_conversation","id":41}'],
  [{ type: 'delete_conversation', id: 41 }, '{"type":"delete_conversation","id":41}'],
  [{ type: 'restore_conversation', id: 41 }, '{"type":"restore_conversation","id":41}'],
  [{ type: 'delete_all_conversations' }, '{"type":"delete_all_conversations"}'],
  [{ type: 'restore_all_conversations' }, '{"type":"restore_all_conversations"}'],
  [{ type: 'forget_fact', id: 16 }, '{"type":"forget_fact","id":16}'],
  [{ type: 'restore_fact', id: 16 }, '{"type":"restore_fact","id":16}'],
  [{ type: 'panel_closed' }, '{"type":"panel_closed"}'],
  [{ type: 'panel_touched' }, '{"type":"panel_touched"}'],
  [{ type: 'set_wake_word', on: true }, '{"type":"set_wake_word","on":true}'],
  [{ type: 'set_wake_word', on: false }, '{"type":"set_wake_word","on":false}'],
] as const)('%o is encoded as the Rust side expects', (message, text) => {
  expect(encodeFromOrb(message)).toBe(text);
});

describe('panel messages', () => {
  test.each([
    ['{"type":"show_panel","panel":"stats"}', { type: 'show_panel', panel: 'stats' }],
    ['{"type":"show_panel","panel":"camera"}', { type: 'show_panel', panel: 'camera' }],
    ['{"type":"hide_panel"}', { type: 'hide_panel' }],
  ])('%s parses', (text, message) => {
    expect(parseToOrb(text)).toEqual(message);
  });

  test.each([
    '{"type":"show_panel","panel":"weather"}',
    '{"type":"show_panel","panel":"Stats"}',
    '{"type":"show_panel","panel":"Camera"}',
    '{"type":"show_panel"}',
    '{"type":"show_panel","panel":"stats","extra":1}',
    '{"type":"hide_panel","panel":"stats"}',
  ])('%s is ignored', (text) => {
    expect(parseToOrb(text)).toBeNull();
  });
});

describe('the wake word', () => {
  test.each(['on', 'off', 'failed'])('the status %s parses', (status) => {
    expect(parseToOrb(`{"type":"wake_word","status":"${status}"}`)).toEqual({ type: 'wake_word', status });
  });

  test.each([
    '{"type":"wake_word","status":"loading"}',
    '{"type":"wake_word","status":"On"}',
    '{"type":"wake_word","status":""}',
    '{"type":"wake_word","status":true}',
    '{"type":"wake_word","status":null}',
    '{"type":"wake_word","status":["on"]}',
    '{"type":"wake_word"}',
    '{"type":"wake_word","on":true}',
    '{"type":"wake_word","status":"on","reason":"no model"}',
    '{"type":"set_wake_word","on":true}',
  ])('%s is ignored', (text) => {
    expect(parseToOrb(text)).toBeNull();
  });
});

describe('whether the internet is gone', () => {
  // The same lines as in crates/orb-protocol/tests/internet_tests.rs.
  test.each([true, false])('%s parses', (gone) => {
    expect(parseToOrb(`{"type":"internet","gone":${gone}}`)).toEqual({ type: 'internet', gone });
  });

  test.each([
    '{"type":"internet"}',
    '{"type":"internet","gone":null}',
    '{"type":"internet","gone":"true"}',
    '{"type":"internet","gone":1}',
    '{"type":"internet","gone":true,"since":5}',
  ])('%s is ignored', (text) => {
    expect(parseToOrb(text)).toBeNull();
  });
});

describe('stats', () => {
  /** The wire example from crates/orb-protocol, with fields replaced or removed. */
  function stats(changes: Record<string, unknown> = {}, without: readonly string[] = []): string {
    const record: Record<string, unknown> = {
      type: 'stats',
      cpu_percent: 12.5,
      temperature_c: 55.0,
      ram_used_bytes: 2,
      ram_total_bytes: 8,
      storage: { available_bytes: 207_517_036_544, total_bytes: 251_416_899_584 },
      llama: 'up',
      bge: 'down',
      ...changes,
    };
    for (const key of without) {
      delete record[key];
    }
    return JSON.stringify(record);
  }

  test('the wire example parses into a reading', () => {
    expect(
      parseToOrb(
        '{"type":"stats","cpu_percent":12.5,"temperature_c":55.0,"ram_used_bytes":2,"ram_total_bytes":8,"storage":{"available_bytes":207517036544,"total_bytes":251416899584},"llama":"up","bge":"down"}',
      ),
    ).toEqual({
      type: 'stats',
      stats: {
        cpuPercent: 12.5,
        temperatureC: 55,
        ramUsedBytes: 2,
        ramTotalBytes: 8,
        storage: { availableBytes: 207_517_036_544, totalBytes: 251_416_899_584 },
        llama: 'up',
        bge: 'down',
        backup: null,
        disk: null,
      },
    });
  });

  test('an absent storage parses as no reading, not 0', () => {
    expect(parseToOrb(stats({}, ['storage']))).toMatchObject({ stats: { storage: null } });
  });

  test('a reading without both temperature and storage parses', () => {
    expect(parseToOrb(stats({}, ['temperature_c', 'storage']))).toMatchObject({
      stats: { temperatureC: null, storage: null },
    });
  });

  /** The wire example with its `storage` object's fields replaced or removed. */
  function storage(changes: Record<string, unknown> = {}, without: readonly string[] = []): string {
    const object: Record<string, unknown> = { available_bytes: 207_517_036_544, total_bytes: 251_416_899_584, ...changes };
    for (const key of without) {
      delete object[key];
    }
    return stats({ storage: object });
  }

  test.each([
    // [field, value, accepted]
    ['available_bytes', -1, false],
    ['available_bytes', 0, true],
    ['available_bytes', 1.5, false],
    ['available_bytes', '2', false],
    ['available_bytes', null, false],
    ['total_bytes', -1, false],
    ['total_bytes', 0, true],
    ['total_bytes', 251_416_899_584, true],
    ['total_bytes', 8.5, false],
    ['total_bytes', '8', false],
    ['total_bytes', null, false],
  ])('storage %s of %o is accepted: %s', (field, value, accepted) => {
    expect(parseToOrb(storage({ [field]: value })) !== null).toBe(accepted);
  });

  test.each(['available_bytes', 'total_bytes'])('a storage object without %s is ignored', (field) => {
    expect(parseToOrb(storage({}, [field]))).toBeNull();
  });

  test('a storage object with an extra field is ignored', () => {
    expect(parseToOrb(storage({ used_bytes: 1 }))).toBeNull();
  });

  test.each([null, 0, '251416899584', {}, [], [207_517_036_544, 251_416_899_584]])(
    'a storage of %o is ignored',
    (value) => {
      expect(parseToOrb(stats({ storage: value }))).toBeNull();
    },
  );

  test('an absent temperature parses as no reading, not 0', () => {
    expect(parseToOrb(stats({}, ['temperature_c']))).toMatchObject({ stats: { temperatureC: null } });
  });

  test.each([
    // [field, value, accepted]
    ['cpu_percent', -0.01, false],
    ['cpu_percent', 0, true],
    ['cpu_percent', 100, true],
    ['cpu_percent', 100.01, false],
    ['cpu_percent', null, false],
    ['cpu_percent', '12', false],
    ['temperature_c', -5, true],
    ['temperature_c', 0, true],
    ['temperature_c', null, false],
    ['temperature_c', '55', false],
    ['ram_used_bytes', -1, false],
    ['ram_used_bytes', 0, true],
    ['ram_used_bytes', 1.5, false],
    ['ram_used_bytes', '2', false],
    ['ram_total_bytes', -1, false],
    ['ram_total_bytes', 0, true],
    ['ram_total_bytes', 8_464_105_472, true],
    ['ram_total_bytes', 8.5, false],
    ['llama', 'up', true],
    ['llama', 'down', true],
    ['llama', 'Up', false],
    ['llama', true, false],
    ['bge', 'unknown', false],
  ])('%s of %o is accepted: %s', (field, value, accepted) => {
    expect(parseToOrb(stats({ [field]: value })) !== null).toBe(accepted);
  });

  test.each(['cpu_percent', 'ram_used_bytes', 'ram_total_bytes', 'llama', 'bge'])(
    'a reading without %s is ignored',
    (field) => {
      expect(parseToOrb(stats({}, [field]))).toBeNull();
    },
  );

  test('a reading with an extra field is ignored', () => {
    expect(parseToOrb(stats({ fan_rpm: 1200 }))).toBeNull();
  });

  describe('the backup', () => {
    const FINE = { state: 'fine', last: 'Today, 3:30 AM', copies: 12 };

    test('the wire example parses into the backup and its disk', () => {
      // The example of docs/specs/observability/issues/03-the-backup-on-the-screen.md.
      const example =
        '{"backup":{"database":{"state":"fine","last":"Today, 3:30 AM","copies":12},"files":{"state":"old","last":"Monday 28 December, 3:30 AM","copies":12}},"disk":{"available_bytes":970662608896,"total_bytes":983349346304}}';
      expect(parseToOrb(stats(JSON.parse(example) as Record<string, unknown>))).toMatchObject({
        stats: {
          backup: {
            database: { state: 'fine', last: 'Today, 3:30 AM', copies: 12 },
            files: { state: 'old', last: 'Monday 28 December, 3:30 AM', copies: 12 },
          },
          disk: { availableBytes: 970_662_608_896, totalBytes: 983_349_346_304 },
        },
      });
    });

    test('a backup without its disk parses, and a disk without a backup', () => {
      expect(parseToOrb(stats({ backup: { database: { state: 'unreadable' }, files: FINE } }))).toMatchObject({
        stats: { backup: { database: { state: 'unreadable' }, files: FINE }, disk: null },
      });
      expect(parseToOrb(stats({ disk: { available_bytes: 0, total_bytes: 0 } }))).toMatchObject({
        stats: { backup: null, disk: { availableBytes: 0, totalBytes: 0 } },
      });
    });

    test.each([
      // [the copies of one thing, accepted]
      [FINE, true],
      [{ ...FINE, state: 'old' }, true],
      [{ state: 'none', copies: 0 }, true],
      [{ state: 'unreadable' }, true],
      [{ ...FINE, state: 'Fine' }, false],
      [{ ...FINE, state: 'late' }, false],
      [{ last: 'Today, 3:30 AM', copies: 12 }, false],
      [{ state: 'fine', copies: 12 }, false],
      [{ state: 'old', last: 'Today, 3:30 AM' }, false],
      [{ ...FINE, last: null }, false],
      [{ ...FINE, size_bytes: 1 }, false],
      [{ ...FINE, last: 'a'.repeat(40) }, true],
      [{ ...FINE, last: 'a'.repeat(41) }, false],
      [{ ...FINE, copies: -1 }, false],
      [{ ...FINE, copies: 0 }, true],
      [{ ...FINE, copies: 1.5 }, false],
      [{ ...FINE, copies: 30 }, true],
      [{ ...FINE, copies: 31 }, false],
      [{ state: 'none' }, false],
      [{ state: 'none', copies: 1 }, false],
      [{ ...FINE, state: 'none' }, false],
      [{ state: 'unreadable', copies: 0 }, false],
      [{ state: 'unreadable', last: 'Today, 3:30 AM' }, false],
      [null, false],
      ['fine', false],
      [[], false],
    ])('copies of %o are accepted: %s', (copies, accepted) => {
      expect(parseToOrb(stats({ backup: { database: copies, files: FINE } })) !== null).toBe(accepted);
      expect(parseToOrb(stats({ backup: { database: FINE, files: copies } })) !== null).toBe(accepted);
    });

    test.each([null, {}, [], 'fine', { database: FINE }, { files: FINE }, { database: FINE, files: FINE, photos: FINE }])(
      'a backup of %o is ignored',
      (backup) => {
        expect(parseToOrb(stats({ backup }))).toBeNull();
      },
    );

    test.each([null, {}, [], 983_349_346_304, { available_bytes: 1 }, { available_bytes: -1, total_bytes: 8 }, { available_bytes: 1, total_bytes: 8, used_bytes: 7 }])(
      'a disk of %o is ignored',
      (disk) => {
        expect(parseToOrb(stats({ disk }))).toBeNull();
      },
    );
  });
});

describe('the built Panel', () => {
  // The wire examples from crates/orb-protocol/tests/built_panel_tests.rs.
  test.each([
    [
      '{"type":"show_built_panel","title":"Facts","parts":[{"kind":"list","title":"Facts","items":["Darren likes tea","Darren lives in Penang"]}]}',
      { title: 'Facts', parts: [{ kind: 'list', title: 'Facts', items: ['Darren likes tea', 'Darren lives in Penang'] }] },
    ],
    [
      '{"type":"show_built_panel","title":"Note","parts":[{"kind":"card","title":"Reminder","text":"Water the plants"}]}',
      { title: 'Note', parts: [{ kind: 'card', title: 'Reminder', text: 'Water the plants' }] },
    ],
    [
      '{"type":"show_built_panel","title":"Pi","parts":[{"kind":"gauge","source":"cpu"},{"kind":"gauge","source":"temperature"},{"kind":"gauge","source":"ram"},{"kind":"gauge","source":"storage"}]}',
      {
        title: 'Pi',
        parts: [
          { kind: 'gauge', source: 'cpu' },
          { kind: 'gauge', source: 'temperature' },
          { kind: 'gauge', source: 'ram' },
          { kind: 'gauge', source: 'storage' },
        ],
      },
    ],
    [
      '{"type":"show_built_panel","title":"Servers","parts":[{"kind":"gauge","source":"llama"},{"kind":"gauge","source":"bge"}]}',
      { title: 'Servers', parts: [{ kind: 'gauge', source: 'llama' }, { kind: 'gauge', source: 'bge' }] },
    ],
  ])('%s parses', (text, panel) => {
    expect(parseToOrb(text)).toEqual({ type: 'show_built_panel', panel });
  });

  const message = (parts: string, title = '"T"') => `{"type":"show_built_panel","title":${title},"parts":[${parts}]}`;

  test.each([
    // Not in the Catalog.
    message('{"kind":"chart","title":"x"}'),
    message('{"kind":"timer","seconds":600}'),
    message('{"kind":"Card","title":"a","text":"b"}'),
    message('{"title":"a","text":"b"}'),
    message('"card"'),
    message('null'),
    // Unknown gauge sources, and a model writing a gauge's number.
    message('{"kind":"gauge","source":"weather"}'),
    message('{"kind":"gauge","source":"CPU"}'),
    message('{"kind":"gauge"}'),
    message('{"kind":"gauge","source":"cpu","value":12}'),
    // Unknown or missing fields in a part.
    message('{"kind":"card","title":"a","text":"b","html":"<b>"}'),
    message('{"kind":"card","title":"a"}'),
    message('{"kind":"list","title":"a","items":["b"],"extra":1}'),
    message('{"kind":"list","title":"a"}'),
    message('{"kind":"list","title":"a","items":[1]}'),
    message('{"kind":"list","title":"a","items":"b"}'),
    // Unknown or missing fields in the message.
    '{"type":"show_built_panel","title":"T","parts":[{"kind":"gauge","source":"cpu"}],"extra":1}',
    '{"type":"show_built_panel","parts":[{"kind":"gauge","source":"cpu"}]}',
    '{"type":"show_built_panel","title":"T"}',
    message('{"kind":"gauge","source":"cpu"}', 'null'),
    // The built Panel is never shown by name.
    '{"type":"show_panel","panel":"built"}',
  ])('%s is ignored', (text) => {
    expect(parseToOrb(text)).toBeNull();
  });

  const text = (count: number, unit = 'a') => JSON.stringify(unit.repeat(count));
  const gauges = (count: number) => Array.from({ length: count }, () => '{"kind":"gauge","source":"cpu"}').join(',');
  const items = (count: number) => Array.from({ length: count }, () => '"milk"').join(',');

  // The limits of crates/orb-protocol at their edges, as literals (jarvis-ui 12, G4).
  // 🍎 is two UTF-16 units: counting `length` would reject its accepted row.
  test.each([
    ['0 parts', message(gauges(0)), false],
    ['1 part', message(gauges(1)), true],
    ['4 parts', message(gauges(4)), true],
    ['5 parts', message(gauges(5)), false],
    ['0 list items', message(`{"kind":"list","title":"a","items":[${items(0)}]}`), false],
    ['8 list items', message(`{"kind":"list","title":"a","items":[${items(8)}]}`), true],
    ['9 list items', message(`{"kind":"list","title":"a","items":[${items(9)}]}`), false],
    ['card title of 120', message(`{"kind":"card","title":${text(120)},"text":"b"}`), true],
    ['card title of 121', message(`{"kind":"card","title":${text(121)},"text":"b"}`), false],
    ['card text of 120', message(`{"kind":"card","title":"a","text":${text(120)}}`), true],
    ['card text of 121', message(`{"kind":"card","title":"a","text":${text(121)}}`), false],
    ['card text of 120 🍎', message(`{"kind":"card","title":"a","text":${text(120, '🍎')}}`), true],
    ['card text of 121 🍎', message(`{"kind":"card","title":"a","text":${text(121, '🍎')}}`), false],
    ['list title of 120', message(`{"kind":"list","title":${text(120)},"items":["b"]}`), true],
    ['list title of 121', message(`{"kind":"list","title":${text(121)},"items":["b"]}`), false],
    ['list item of 120', message(`{"kind":"list","title":"a","items":["b",${text(120)}]}`), true],
    ['list item of 121', message(`{"kind":"list","title":"a","items":["b",${text(121)}]}`), false],
    ['panel title of 40', message(gauges(1), text(40)), true],
    ['panel title of 41', message(gauges(1), text(41)), false],
  ])('%s', (_, line, accepted) => {
    expect(parseToOrb(line) !== null).toBe(accepted);
  });
});

describe('the calendar', () => {
  // The same line as A_WEEK in crates/orb-protocol/tests/calendar_panel_tests.rs.
  const A_WEEK =
    '{"type":"show_calendar","view":"list","title":"This week","days":[{"label":"Today","events":[{"time":"All day","title":"Mum\'s birthday","next":false},{"time":"2:00 PM to 3:00 PM","title":"Dentist","place":"Gurney Plaza","next":true}]},{"label":"Friday 1 January","events":[{"time":"All day","title":"Busy","next":false}]}],"has_more":true}';

  test('the wire example parses, an absent place as null', () => {
    expect(parseToOrb(A_WEEK)).toEqual({
      type: 'show_calendar',
      panel: {
        view: 'list',
        title: 'This week',
        days: [
          {
            label: 'Today',
            events: [
              { time: 'All day', title: "Mum's birthday", place: null, next: false },
              { time: '2:00 PM to 3:00 PM', title: 'Dentist', place: 'Gurney Plaza', next: true },
            ],
          },
          { label: 'Friday 1 January', events: [{ time: 'All day', title: 'Busy', place: null, next: false }] },
        ],
        hasMore: true,
      },
    });
  });

  // The same line as A_RING in crates/orb-protocol/tests/calendar_panel_tests.rs.
  const A_RING =
    '{"type":"show_calendar","view":"ring","title":"This week","days":[{"label":"Today","events":[{"time":"2:00 PM to 3:00 PM","title":"Dentist","next":true}]},{"label":"Tomorrow","events":[]},{"label":"Thursday 31 December","events":[{"time":"Until 2 January","title":"Camp","next":false}]}],"has_more":false}';

  test('the ring parses, with a day on which nothing is planned', () => {
    expect(parseToOrb(A_RING)).toEqual({
      type: 'show_calendar',
      panel: {
        view: 'ring',
        title: 'This week',
        days: [
          { label: 'Today', events: [{ time: '2:00 PM to 3:00 PM', title: 'Dentist', place: null, next: true }] },
          { label: 'Tomorrow', events: [] },
          { label: 'Thursday 31 December', events: [{ time: 'Until 2 January', title: 'Camp', place: null, next: false }] },
        ],
        hasMore: false,
      },
    });
  });

  // Each replaces the first match in the valid line.
  test.each([
    ['"view":"list",', ''],
    ['"view":"list"', '"view":"wheel"'],
    ['"view":"list"', '"view":"toString"'],
    ['"view":"list"', '"view":null'],
    ['"title":"This week",', ''],
    [',"has_more":true', ''],
    ['"has_more":true', '"has_more":1'],
    ['"has_more":true', '"has_more":null'],
    ['"has_more":true', '"has_more":true,"extra":1'],
    ['"label":"Today",', ''],
    ['"label":"Today",', '"label":"Today","date":"x",'],
    ['"time":"All day",', ''],
    ['"title":"Mum\'s birthday",', ''],
    ['"title":"Mum\'s birthday",', '"title":null,'],
    [',"next":false', ''],
    ['"next":false', '"next":"no"'],
    ['"place":"Gurney Plaza"', '"place":null'],
    ['"next":true', '"next":true,"guests":[]'],
    ['[{"time":"All day","title":"Busy","next":false}]', '{}'],
    ['{"label":"Friday 1 January"', 'null,{"label":"Friday 1 January"'],
  ])('with %s replaced by %s it is ignored', (from, to) => {
    const line = A_WEEK.replace(from, to);
    expect(line).not.toBe(A_WEEK);
    expect(parseToOrb(line)).toBeNull();
  });

  test('the calendar is never shown by name', () => {
    expect(parseToOrb('{"type":"show_panel","panel":"calendar"}')).toBeNull();
  });

  const text = (count: number, unit = 'a') => unit.repeat(count);
  const event = (changes: object = {}) => ({ time: 'All day', title: 'Busy', next: false, ...changes });
  /** A calendar with these numbers of events on its days. */
  const days = (...counts: number[]) =>
    counts.map((count) => ({ label: 'Today', events: Array.from({ length: count }, () => event()) }));
  const calendar = (changes: object = {}) =>
    JSON.stringify({ type: 'show_calendar', view: 'list', title: 'T', days: days(1), has_more: false, ...changes });
  const one = (changes: object) => calendar({ days: [{ label: 'Today', events: [event(changes)] }] });

  // The limits of crates/orb-protocol at their edges, as literals (calendar 04).
  test.each([
    ['title of 40', calendar({ title: text(40) }), true],
    ['title of 41', calendar({ title: text(41) }), false],
    ['0 days', calendar({ days: [] }), false],
    ['1 day', calendar({ days: days(1) }), true],
    ['8 days', calendar({ days: days(1, 1, 1, 1, 1, 1, 1, 1) }), true],
    ['9 days', calendar({ days: days(1, 1, 1, 1, 1, 1, 1, 1, 1) }), false],
    ['a day with 0 events', calendar({ days: days(0) }), true],
    ['8 events on one day', calendar({ days: days(8) }), true],
    ['9 events on one day', calendar({ days: days(9) }), false],
    ['8 events over three days', calendar({ days: days(3, 3, 2) }), true],
    ['9 events over three days', calendar({ days: days(3, 3, 3) }), false],
    ['16 events in a ring', calendar({ view: 'ring', days: days(16) }), true],
    ['17 events in a ring', calendar({ view: 'ring', days: days(17) }), false],
    ['16 events over eight days of a ring', calendar({ view: 'ring', days: days(2, 2, 2, 2, 2, 2, 2, 2) }), true],
    ['17 events over eight days of a ring', calendar({ view: 'ring', days: days(3, 2, 2, 2, 2, 2, 2, 2) }), false],
    ['0 days of a ring', calendar({ view: 'ring', days: [] }), false],
    ['8 days of a ring', calendar({ view: 'ring', days: days(0, 0, 0, 0, 0, 0, 0, 0) }), true],
    ['9 days of a ring', calendar({ view: 'ring', days: days(0, 0, 0, 0, 0, 0, 0, 0, 0) }), false],
    ['label of 40 🍎', calendar({ days: [{ label: text(40, '🍎'), events: [event()] }] }), true],
    ['label of 41', calendar({ days: [{ label: text(41), events: [event()] }] }), false],
    ['time of 40 🍎', one({ time: text(40, '🍎') }), true],
    ['time of 41', one({ time: text(41) }), false],
    ['event title of 120 🍎', one({ title: text(120, '🍎') }), true],
    ['event title of 121', one({ title: text(121) }), false],
    ['place of 120 🍎', one({ place: text(120, '🍎') }), true],
    ['place of 121', one({ place: text(121) }), false],
    [
      '2 next events on different days',
      calendar({ days: ['Today', 'Tomorrow'].map((label) => ({ label, events: [event({ next: true })] })) }),
      false,
    ],
  ])('%s', (_, line, accepted) => {
    expect(parseToOrb(line) !== null).toBe(accepted);
  });
});

describe('the board', () => {
  // The lines of work-board 03, word for word: the contract with Jarvis.
  const TICKET_BOARD =
    '{"type":"show_board","as_of":"Files of 29 December","todo":{"total":1,"cards":[{"id":"panel-touch","area":"Planned","title":"Touching the Panels","note":"Not planned in detail yet","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":1,"cards":[{"id":"work-board/01-read-and-send-the-board","area":"The work board 01","title":"Read the ticket files and send the board","goal":"a board.","checks":[{"number":2,"text":"It opens","met":true}],"met":1,"total":1}]},"bin":{"total":0,"cards":[]}}';

  test("the ticket's board parses", () => {
    const empty = { total: 0, cards: [] };
    expect(parseToOrb(TICKET_BOARD)).toEqual({
      type: 'show_board',
      panel: {
        asOf: 'Files of 29 December',
        todo: {
          total: 1,
          cards: [{ id: 'panel-touch', area: 'Planned', title: 'Touching the Panels', note: 'Not planned in detail yet', goal: null, checks: [], met: 0, total: 0 }],
        },
        doing: empty,
        waiting: empty,
        done: {
          total: 1,
          cards: [
            {
              id: 'work-board/01-read-and-send-the-board',
              area: 'The work board 01',
              title: 'Read the ticket files and send the board',
              note: null,
              goal: 'a board.',
              checks: [{ number: 2, text: 'It opens', met: true }],
              met: 1,
              total: 1,
            },
          ],
        },
        bin: empty,
      },
    });
  });

  test("the ticket's refusal parses, and its move and tick are sent exactly so", () => {
    const card = 'work-board/02-the-board-on-the-screen';
    expect(parseToOrb('{"type":"board_refused","card":"work-board/02-the-board-on-the-screen","reason":"Not done yet. 2 checks are still open."}')).toEqual({
      type: 'board_refused',
      card,
      reason: 'Not done yet. 2 checks are still open.',
    });
    expect(encodeFromOrb({ type: 'move_card', card, to: 'doing' })).toBe(
      '{"type":"move_card","card":"work-board/02-the-board-on-the-screen","to":"doing"}',
    );
    expect(encodeFromOrb({ type: 'tick_check', card, number: 3, met: true })).toBe(
      '{"type":"tick_check","card":"work-board/02-the-board-on-the-screen","number":3,"met":true}',
    );
  });

  const A_BOARD =
    '{"type":"show_board","as_of":"Files of 29 December","todo":{"total":3,"cards":[{"id":"timers/11-rename","area":"Timers 11","title":"Rename a running timer","goal":"A running timer can get another name.","checks":[{"number":1,"text":"The new name shows at once","met":false}],"met":0,"total":1},{"id":"panel-touch","area":"Planned","title":"Touching the Panels","note":"Not planned in detail yet","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":1,"cards":[{"id":"calendar/04-the-panel","area":"Google Calendar 04","title":"The Calendar Panel","note":"Darren sees it on the real screen","goal":"a Panel made for events.","checks":[{"number":2,"text":"Darren has seen it","met":false},{"number":1,"text":"It opens over the camera","met":true}],"met":1,"total":2}]},"done":{"total":70,"cards":[]},"bin":{"total":0,"cards":[]}}';

  test('the wire example parses, an absent note or goal as null', () => {
    expect(parseToOrb(A_BOARD)).toEqual({
      type: 'show_board',
      panel: {
        asOf: 'Files of 29 December',
        todo: {
          total: 3,
          cards: [
            {
              id: 'timers/11-rename',
              area: 'Timers 11',
              title: 'Rename a running timer',
              note: null,
              goal: 'A running timer can get another name.',
              checks: [{ number: 1, text: 'The new name shows at once', met: false }],
              met: 0,
              total: 1,
            },
            { id: 'panel-touch', area: 'Planned', title: 'Touching the Panels', note: 'Not planned in detail yet', goal: null, checks: [], met: 0, total: 0 },
          ],
        },
        doing: { total: 0, cards: [] },
        waiting: {
          total: 1,
          cards: [
            {
              id: 'calendar/04-the-panel',
              area: 'Google Calendar 04',
              title: 'The Calendar Panel',
              note: 'Darren sees it on the real screen',
              goal: 'a Panel made for events.',
              checks: [
                { number: 2, text: 'Darren has seen it', met: false },
                { number: 1, text: 'It opens over the camera', met: true },
              ],
              met: 1,
              total: 2,
            },
          ],
        },
        done: { total: 70, cards: [] },
        bin: { total: 0, cards: [] },
      },
    });
  });

  // Each replaces the first match in the valid line.
  test.each([
    [',"done":{"total":70,"cards":[]}', ''],
    [',"bin":{"total":0,"cards":[]}', ''],
    ['"done":{"total":70,"cards":[]}', '"done":70'],
    ['"done":{"total":70', '"done":{"total":-1'],
    ['"done":{"total":70', '"done":{"total":1.5'],
    ['"done":{"total":70', '"done":{"total":"70"'],
    ['"bin":', '"left":1,"bin":'],
    ['"id":"timers/11-rename",', ''],
    ['"id":"timers/11-rename"', '"id":11'],
    ['"number":1,', ''],
    ['"number":1', '"number":"1"'],
    ['"number":1', '"number":1.5'],
    ['"as_of":"Files of 29 December",', ''],
    ['"as_of":"Files of 29 December"', '"as_of":null'],
    ['"doing":{"total":0,"cards":[]},', ''],
    ['"doing":{"total":0,"cards":[]}', '"doing":null'],
    ['{"total":0,"cards":[]}', '{"total":0,"cards":[],"x":1}'],
    ['{"total":0,"cards":[]}', '{"cards":[]}'],
    ['{"total":0,"cards":[]}', '{"total":0,"cards":{}}'],
    ['{"total":0,"cards":[]}', '{"total":1,"cards":[null]}'],
    ['"area":"Timers 11",', ''],
    ['"area":"Timers 11"', '"area":"Timers 11","file":1'],
    ['"title":"Rename a running timer",', ''],
    ['"goal":"A running timer can get another name."', '"goal":null'],
    ['"note":"Not planned in detail yet"', '"note":null'],
    ['"met":false}', '"met":false,"x":1}'],
    ['"met":false}', '"met":0}'],
    ['{"number":1,"text":"The new name shows at once","met":false}', '"The new name shows at once"'],
    [',"met":0,"total":1}', ',"total":1}'],
    [',"met":0,"total":1}', ',"met":0}'],
    // The limits hold on the wire too.
    ['"total":3,', '"total":1,'],
  ])('with %s replaced by %s it is ignored', (from, to) => {
    const line = A_BOARD.replace(from, to);
    expect(line).not.toBe(A_BOARD);
    expect(parseToOrb(line)).toBeNull();
  });

  test('the board is never shown by name', () => {
    expect(parseToOrb('{"type":"show_panel","panel":"board"}')).toBeNull();
  });

  const text = (count: number, unit = 'a') => unit.repeat(count);
  const card = (changes: object = {}) => ({ id: 'a', area: 'A', title: 't', checks: [], met: 0, total: 0, ...changes });
  const cards = (count: number, total = count) => ({ total, cards: Array.from({ length: count }, () => card()) });
  const board = (changes: object = {}) =>
    JSON.stringify({ type: 'show_board', as_of: 'Files of today', todo: cards(0), doing: cards(0), waiting: cards(0), done: cards(0), bin: cards(0), ...changes });
  /** A board whose second card in "In progress" has these changes. */
  const second = (changes: object) => board({ doing: { total: 2, cards: [card(), card(changes)] } });
  const checks = (count: number) => Array.from({ length: count }, (_, index) => ({ number: index + 1, text: 'c', met: false }));
  const secondCheck = (value: string) => second({ checks: [{ number: 1, text: 'c', met: false }, { number: 2, text: value, met: true }], met: 1, total: 2 });

  const numbered = (number: number) => second({ checks: [{ number, text: 'c', met: false }], total: 1 });
  const refusal = (changes: object) => JSON.stringify({ type: 'board_refused', card: 'a', reason: 'No.', ...changes });

  // The limits of crates/orb-protocol at their edges, as literals (work-board 01 and 03).
  test.each([
    ['as_of of 40 🍎', board({ as_of: text(40, '🍎') }), true],
    ['as_of of 41', board({ as_of: text(41) }), false],
    ['12 cards to do', board({ todo: cards(12) }), true],
    ['13 cards to do', board({ todo: cards(13) }), false],
    ['12 cards in progress', board({ doing: cards(12) }), true],
    ['13 cards in progress', board({ doing: cards(13) }), false],
    ['12 cards waiting', board({ waiting: cards(12) }), true],
    ['13 cards waiting', board({ waiting: cards(13) }), false],
    ['100 cards done', board({ done: cards(100, 1234) }), true],
    ['101 cards done', board({ done: cards(101, 1234) }), false],
    ['12 cards in the bin', board({ bin: cards(12) }), true],
    ['13 cards in the bin', board({ bin: cards(13) }), false],
    ['an id of 120', second({ id: text(120) }), true],
    ['an id of 121', second({ id: text(121) }), false],
    ['an id of 0', second({ id: '' }), false],
    ['an id of every character', second({ id: 'aZ0-_./9' }), true],
    ['an id with two slashes', second({ id: 'a/b/c' }), false],
    ['an id with a space', second({ id: 'a b' }), false],
    ['an id with a line end', second({ id: 'a\n' }), false],
    ['an id with an umlaut', second({ id: 'ä' }), false],
    ['check number 1', numbered(1), true],
    ['check number 0', numbered(0), false],
    ['check number 4294967295', numbered(4_294_967_295), true],
    ['check number 4294967296', numbered(4_294_967_296), false],
    ['a reason of 120 🍎', refusal({ reason: text(120, '🍎') }), true],
    ['a reason of 121', refusal({ reason: text(121) }), false],
    ['a refusal of an id of 120', refusal({ card: text(120) }), true],
    ['a refusal of an id of 121', refusal({ card: text(121) }), false],
    ['a refusal with more', refusal({ to: 'done' }), false],
    ['a refusal without a card', refusal({ card: undefined }), false],
    ['more cards counted than sent', board({ todo: cards(2, 90) }), true],
    ['as many counted as sent', board({ waiting: cards(2, 2) }), true],
    ['fewer counted than sent', board({ waiting: cards(2, 1) }), false],
    ['area of 40 🍎', second({ area: text(40, '🍎') }), true],
    ['area of 41', second({ area: text(41) }), false],
    ['title of 90 🍎', second({ title: text(90, '🍎') }), true],
    ['title of 91', second({ title: text(91) }), false],
    ['note of 160 🍎', second({ note: text(160, '🍎') }), true],
    ['note of 161', second({ note: text(161) }), false],
    ['goal of 400 🍎', second({ goal: text(400, '🍎') }), true],
    ['goal of 401', second({ goal: text(401) }), false],
    ['12 checks', second({ checks: checks(12), total: 12 }), true],
    ['13 checks', second({ checks: checks(13), total: 13 }), false],
    ['more checks counted than sent', second({ checks: checks(2), total: 30 }), true],
    ['fewer checks counted than sent', second({ checks: checks(2), total: 1 }), false],
    ['all met', second({ met: 5, total: 5 }), true],
    ['more met than there are', second({ met: 6, total: 5 }), false],
    ['check of 160 🍎', secondCheck(text(160, '🍎')), true],
    ['check of 161', secondCheck(text(161)), false],
    // The counts are a u32 in Rust.
    ['4294967295 cards in all', board({ todo: cards(1, 4_294_967_295) }), true],
    ['4294967296 cards in all', board({ todo: cards(1, 4_294_967_296) }), false],
    ['4294967296 checks in all', second({ total: 4_294_967_296 }), false],
  ])('%s', (_, line, accepted) => {
    expect(parseToOrb(line) !== null).toBe(accepted);
  });
});

describe('the activity', () => {
  // The example of observability 02, word for word: the contract with Jarvis.
  const TICKET_ACTIVITY = `{"type":"show_activity",
 "today":{"answers":12,"failed":1,"average_ms":3400},
 "answers":[
  {"id":491,"day":"Today","time":"2:31 PM","kind":"question","outcome":"answered","asked":"What do I have on Friday?","replied":"You have two events on Friday, sir.","total_ms":8727,"first_sound_ms":9100,
   "steps":[{"kind":"model","ms":1200},{"kind":"tool","name":"Calendar","ms":5000,"outcome":"done"},{"kind":"model","ms":2000}]},
  {"id":490,"day":"Today","time":"2:28 PM","kind":"code","outcome":"answered","total_ms":21000,
   "steps":[],"code":{"model":"deepseek","requests":6,"input_tokens":45185,"output_tokens":1053,"files":["src/features/timers/mod.rs"],"more_files":0}}]}`;

  test("the ticket's example parses, what is absent as null", () => {
    expect(parseToOrb(TICKET_ACTIVITY)).toEqual({
      type: 'show_activity',
      panel: {
        today: { answers: 12, failed: 1, averageMs: 3400 },
        answers: [
          {
            id: 491,
            day: 'Today',
            time: '2:31 PM',
            kind: 'question',
            outcome: 'answered',
            asked: 'What do I have on Friday?',
            replied: 'You have two events on Friday, sir.',
            totalMs: 8727,
            firstSoundMs: 9100,
            steps: [
              { kind: 'model', ms: 1200 },
              { kind: 'tool', name: 'Calendar', ms: 5000, outcome: 'done' },
              { kind: 'model', ms: 2000 },
            ],
            code: null,
          },
          {
            id: 490,
            day: 'Today',
            time: '2:28 PM',
            kind: 'code',
            outcome: 'answered',
            asked: null,
            replied: null,
            totalMs: 21000,
            firstSoundMs: null,
            steps: [],
            code: { model: 'deepseek', requests: 6, inputTokens: 45185, outputTokens: 1053, files: ['src/features/timers/mod.rs'], moreFiles: 0 },
          },
        ],
      },
    });
  });

  // Each replaces the first match in the ticket's example.
  test.each([
    ['"average_ms":3400', '"average_ms":null'],
    ['"average_ms":3400', '"average_ms":3400.5'],
    ['"average_ms":3400', '"average_ms":-1'],
    ['"answers":12,', ''],
    ['"failed":1,', ''],
    ['"failed":1', '"failed":"1"'],
    ['"failed":1', '"failed":1,"stopped":0'],
    ['"today":{"answers":12,"failed":1,"average_ms":3400},', ''],
    ['"today":', '"yesterday":1,"today":'],
    ['"id":491,', ''],
    ['"id":491', '"id":"491"'],
    ['"id":491', '"id":-1'],
    ['"id":491', '"id":491,"title":"x"'],
    ['"day":"Today",', ''],
    ['"time":"2:31 PM",', ''],
    ['"time":"2:31 PM"', '"time":null'],
    ['"kind":"question",', ''],
    ['"kind":"question"', '"kind":"Question"'],
    ['"kind":"question"', '"kind":"warning"'],
    ['"outcome":"answered",', ''],
    ['"outcome":"answered"', '"outcome":"done"'],
    ['"asked":"What do I have on Friday?"', '"asked":null'],
    ['"asked":"What do I have on Friday?"', '"asked":["What"]'],
    ['"replied":"You have two events on Friday, sir."', '"replied":null'],
    ['"total_ms":8727', '"total_ms":null'],
    ['"total_ms":8727', '"total_ms":"8727"'],
    ['"first_sound_ms":9100', '"first_sound_ms":null'],
    ['"kind":"model","ms":1200', '"kind":"model","ms":null'],
    ['"kind":"model","ms":1200', '"kind":"thinking","ms":1200'],
    ['"kind":"model","ms":1200', '"kind":"model","ms":1200,"name":"Gemma"'],
    ['"kind":"model","ms":1200', '"kind":"model","ms":1200,"outcome":"done"'],
    ['"kind":"model","ms":1200', '"ms":1200'],
    ['{"kind":"model","ms":1200}', 'null'],
    ['"name":"Calendar",', ''],
    [',"outcome":"done"', ''],
    ['"outcome":"done"', '"outcome":"answered"'],
    ['"outcome":"done"', '"outcome":"done","arguments":"{}"'],
    ['"steps":[],', ''],
    ['"steps":[]', '"steps":null'],
    ['"code":{"model":"deepseek"', '"code":null,"x":{"model":"deepseek"'],
    ['"model":"deepseek",', ''],
    ['"requests":6,', ''],
    ['"requests":6', '"requests":6.5'],
    ['"input_tokens":45185', '"input_tokens":null'],
    ['"output_tokens":1053', '"output_tokens":"1053"'],
    ['"files":["src/features/timers/mod.rs"],', ''],
    ['"files":["src/features/timers/mod.rs"]', '"files":[1]'],
    [',"more_files":0', ''],
    ['"more_files":0', '"more_files":0,"cost":1'],
  ])('with %s replaced by %s it is ignored', (from, to) => {
    const line = TICKET_ACTIVITY.replace(from, to);
    expect(line).not.toBe(TICKET_ACTIVITY);
    expect(parseToOrb(line)).toBeNull();
  });

  test('it is never shown by name', () => {
    expect(parseToOrb('{"type":"show_panel","panel":"activity"}')).toBeNull();
  });

  const text = (count: number, unit = 'a') => unit.repeat(count);
  const answer = (changes: object = {}) => ({ id: 1, day: 'Today', time: '1:00 PM', kind: 'question', outcome: 'answered', steps: [], ...changes });
  const activity = (answers: readonly object[], today: object = {}) =>
    JSON.stringify({ type: 'show_activity', today: { answers: 0, failed: 0, ...today }, answers });
  /** An activity whose second answer has these changes. */
  const second = (changes: object) => activity([answer(), answer(changes)]);
  const code = (changes: object) => second({ kind: 'code', code: { model: 'm', requests: 1, files: [], more_files: 0, ...changes } });
  const tool = (changes: object) => second({ steps: [{ kind: 'model' }, { kind: 'tool', name: 'Clock', outcome: 'done', ...changes }] });
  const many = <T,>(count: number, one: T) => Array.from({ length: count }, () => one);
  const MOST = Number.MAX_SAFE_INTEGER;

  test.each([
    ['no answers', activity([]), true],
    ['20 answers', activity(many(20, answer())), true],
    ['21 answers', activity(many(21, answer())), false],
    ['two answers with one id', activity([answer({ id: 7 }), answer({ id: 7, kind: 'code' })]), true],
    ['6 steps', second({ steps: many(6, { kind: 'memory' }) }), true],
    ['7 steps', second({ steps: many(7, { kind: 'memory' }) }), false],
    ['12 files', code({ files: many(12, 'a.rs') }), true],
    ['13 files', code({ files: many(13, 'a.rs') }), false],
    ['a question of 500 🍎', second({ asked: text(500, '🍎') }), true],
    ['a question of 501', second({ asked: text(501) }), false],
    ['a reply of 1000 🍎', second({ replied: text(1000, '🍎') }), true],
    ['a reply of 1001', second({ replied: text(1001) }), false],
    ['a reply with line breaks', second({ replied: 'a\n\nb' }), true],
    ['a day of 40 🍎', second({ day: text(40, '🍎') }), true],
    ['a day of 41', second({ day: text(41) }), false],
    ['a time of 40 🍎', second({ time: text(40, '🍎') }), true],
    ['a time of 41', second({ time: text(41) }), false],
    ["a tool's name of 40 🍎", tool({ name: text(40, '🍎') }), true],
    ["a tool's name of 41", tool({ name: text(41) }), false],
    ['a model of 40 🍎', code({ model: text(40, '🍎') }), true],
    ['a model of 41', code({ model: text(41) }), false],
    ['a file of 120 🍎', code({ files: [text(120, '🍎')] }), true],
    ['a file of 121', code({ files: [text(121)] }), false],
    ['a question with what a code question sent', code({}).replace('"kind":"code"', '"kind":"question"'), false],
    ['all failed', activity([], { answers: 3, failed: 3 }), true],
    ['more failed than there are', activity([], { answers: 3, failed: 4 }), false],
    ['a reminder', second({ kind: 'reminder' }), true],
    ['a failure', second({ outcome: 'failed' }), true],
    ['a stopped answer', second({ outcome: 'stopped' }), true],
    ['a failed tool', tool({ outcome: 'failed' }), true],
    ['a refused tool', tool({ outcome: 'refused' }), true],
    ['a tool that did not finish', tool({ outcome: 'not_finished' }), true],
    // The counts are a u32 in Rust; the times and tokens as large as JavaScript reads exactly.
    ['4294967295 more files', code({ more_files: 4_294_967_295 }), true],
    ['4294967296 more files', code({ more_files: 4_294_967_296 }), false],
    ['4294967296 answers today', activity([], { answers: 4_294_967_296 }), false],
    ['the longest total', second({ total_ms: MOST }), true],
    ['a longer total', second({ total_ms: MOST + 1 }), false],
    ['the most tokens', code({ input_tokens: MOST }), true],
    ['more tokens', code({ input_tokens: MOST + 1 }), false],
  ])('%s', (_, line, accepted) => {
    expect(parseToOrb(line) !== null).toBe(accepted);
  });
});

describe('the memory', () => {
  // The example of memory-quality 11, word for word: the contract with Jarvis.
  const TICKET_MEMORY = `{"type":"show_memory",
 "facts":[{"id":13,"text":"The user has a job.","origin":"noted","day":"29 December"}],
 "removed":{"id":16,"text":"The user is weak."}}`;

  test("the ticket's example parses, with and without a fact to put back", () => {
    const facts = [{ id: 13, text: 'The user has a job.', origin: 'noted', day: '29 December' }];
    expect(parseToOrb(TICKET_MEMORY)).toEqual({ type: 'show_memory', panel: { facts, removed: { id: 16, text: 'The user is weak.' } } });
    expect(parseToOrb(JSON.stringify({ type: 'show_memory', facts }))).toEqual({ type: 'show_memory', panel: { facts, removed: null } });
  });

  test('a refusal says why', () => {
    expect(parseToOrb('{"type":"memory_refused","reason":"The list is full."}')).toEqual({ type: 'memory_refused', reason: 'The list is full.' });
  });

  // Each replaces the first match in the ticket's example.
  test.each([
    ['"id":13,', ''],
    ['"id":13', '"id":-1'],
    ['"id":13', '"id":"13"'],
    ['"id":13', '"id":13,"kind":"x"'],
    ['"text":"The user has a job.",', ''],
    ['"text":"The user has a job."', '"text":null'],
    ['"origin":"noted",', ''],
    ['"origin":"noted"', '"origin":"Noted"'],
    ['"origin":"noted"', '"origin":"stated"'],
    [',"day":"29 December"', ''],
    ['"day":"29 December"', '"day":29'],
    ['{"id":13', 'null,{"id":13'],
    ['"facts":', '"total":1,"facts":'],
    ['"facts":[', '"facts":{},"x":['],
    ['"removed":{"id":16,"text":"The user is weak."}', '"removed":null'],
    ['{"id":16,', '{'],
    ['{"id":16', '{"id":1.5'],
    [',"text":"The user is weak."', ''],
    ['"text":"The user is weak."', '"text":"The user is weak.","origin":"noted"'],
  ])('with %s replaced by %s it is ignored', (from, to) => {
    const line = TICKET_MEMORY.replace(from, to);
    expect(line).not.toBe(TICKET_MEMORY);
    expect(parseToOrb(line)).toBeNull();
  });

  const text = (count: number) => '🍎'.repeat(count);
  const fact = (changes: object = {}) => ({ id: 1, text: 'x', origin: 'told', day: 'Today', ...changes });
  /** A memory whose second fact has these changes. */
  const second = (changes: object) => JSON.stringify({ type: 'show_memory', facts: [fact(), fact(changes)] });
  const many = (count: number) => JSON.stringify({ type: 'show_memory', facts: Array.from({ length: count }, () => fact()) });
  const removed = (changes: object) => JSON.stringify({ type: 'show_memory', facts: [], removed: { id: 1, text: 'x', ...changes } });
  const refusal = (changes: object) => JSON.stringify({ type: 'memory_refused', reason: 'No.', ...changes });

  // The ticket sets 400 facts and 200 characters; a day and a reason are as long as the board's.
  test.each([
    ['no facts', many(0), true],
    ['400 facts', many(400), true],
    ['401 facts', many(401), false],
    ['a fact of 200', second({ text: text(200) }), true],
    ['a fact of 201', second({ text: text(201) }), false],
    ['a day of 40', second({ day: text(40) }), true],
    ['a day of 41', second({ day: text(41) }), false],
    ['the highest id', second({ id: Number.MAX_SAFE_INTEGER }), true],
    ['a higher id', second({ id: Number.MAX_SAFE_INTEGER + 1 }), false],
    ['a deleted fact of 200', removed({ text: text(200) }), true],
    ['a deleted fact of 201', removed({ text: text(201) }), false],
    ['a reason of 120', refusal({ reason: text(120) }), true],
    ['a reason of 121', refusal({ reason: text(121) }), false],
    ['a refusal with more', refusal({ id: 16 }), false],
    ['a refusal without a reason', refusal({ reason: undefined }), false],
    ['the memory by name', '{"type":"show_panel","panel":"memory"}', false],
  ])('%s', (_, line, accepted) => {
    expect(parseToOrb(line) !== null).toBe(accepted);
  });
});

describe('a search', () => {
  const EXAMPLE = `{"type":"show_search","id":1767100000000,"results":[{"title":"Things to do in Seoul","site":"visitkorea.or.kr",
 "text":"Palaces, markets and food.","picture":true}]}`;
  const result = (changes: object = {}) => ({ title: 'a', site: 'b', text: '', picture: false, ...changes });
  const search = (results: unknown, changes: object = {}) => JSON.stringify({ type: 'show_search', id: 1, results, ...changes });
  const many = (count: number) => search(Array.from({ length: count }, () => result()));

  test('is read as Jarvis sends it', () => {
    expect(parseToOrb(EXAMPLE)).toEqual({
      type: 'show_search',
      panel: { id: 1_767_100_000_000, results: [{ title: 'Things to do in Seoul', site: 'visitkorea.or.kr', text: 'Palaces, markets and food.', hasPicture: true }] },
    });
  });

  // The limits of `orb_protocol`: 1 to 8 results, 120, 40 and 300 characters.
  test.each([
    ['no results', many(0), false],
    ['1 result', many(1), true],
    ['8 results', many(8), true],
    ['9 results', many(9), false],
    ['a title of 120', search([result({ title: '🍜'.repeat(120) })]), true],
    ['a title of 121', search([result({ title: 'a'.repeat(121) })]), false],
    ['a site of 40', search([result({ site: 'a'.repeat(40) })]), true],
    ['a site of 41', search([result({ site: 'a'.repeat(41) })]), false],
    ['a text of 300', search([result({ text: 'é'.repeat(300) })]), true],
    ['a text of 301', search([result(), result({ text: 'a'.repeat(301) })]), false],
    ['a picture that is an address', search([result({ picture: 'https://example.com/a.jpg' })]), false],
    ['an unknown field', search([result({ url: 'https://example.com' })]), false],
    ['no picture field', search([{ title: 'a', site: 'b', text: '' }]), false],
    ['an unknown field beside the results', search([result()], { query: 'a' }), false],
    ['a negative id', search([result()], { id: -1 }), false],
    ['an id that JavaScript cannot hold', search([result()], { id: 2 ** 53 }), false],
    ['results that are no list', search({}), false],
    ['a search by name', '{"type":"show_panel","panel":"search"}', false],
  ])('%s', (_, line, isRead) => {
    expect(parseToOrb(line) !== null).toBe(isRead);
  });
});

describe('the conversations', () => {
  // The lines of `conversations_panel_tests.rs`, word for word: the contract with Jarvis.
  const LIST =
    '{"type":"show_conversations","conversations":[{"id":41,"title":"what should i pack for korea","day":"Yesterday","time":"9:12 PM","present":false}],"total":118}';
  const OPENED =
    '{"type":"show_conversation","id":41,"exchanges":[{"asked":"what should i pack for korea","replied":"A warm coat, sir."},{"replied":"Your timer is up, sir."},{"asked":"are you there"}],"has_more":true}';
  const AFTER_A_DELETE = '{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"one","id":41,"title":"what should i pack for korea"}}';
  const AFTER_ALL = '{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"all","count":118}}';
  const REFUSED = '{"type":"conversation_refused","id":41,"reason":"That conversation is gone."}';
  const ALL_REFUSED = '{"type":"conversation_refused","reason":"I cannot save that right now."}';

  test('the lines Jarvis writes parse', () => {
    expect(parseToOrb(LIST)).toEqual({
      type: 'show_conversations',
      panel: { conversations: [{ id: 41, title: 'what should i pack for korea', day: 'Yesterday', time: '9:12 PM', isPresent: false }], total: 118, removed: null },
    });
    expect(parseToOrb(AFTER_A_DELETE)).toEqual({
      type: 'show_conversations',
      panel: { conversations: [], total: 0, removed: { kind: 'one', id: 41, title: 'what should i pack for korea' } },
    });
    expect(parseToOrb(AFTER_ALL)).toEqual({ type: 'show_conversations', panel: { conversations: [], total: 0, removed: { kind: 'all', count: 118 } } });
    expect(parseToOrb(OPENED)).toEqual({
      type: 'show_conversation',
      conversation: {
        id: 41,
        exchanges: [
          { asked: 'what should i pack for korea', replied: 'A warm coat, sir.' },
          { asked: null, replied: 'Your timer is up, sir.' },
          { asked: 'are you there', replied: null },
        ],
        hasMore: true,
      },
    });
    expect(parseToOrb(REFUSED)).toEqual({ type: 'conversation_refused', id: 41, reason: 'That conversation is gone.' });
    expect(parseToOrb(ALL_REFUSED)).toEqual({ type: 'conversation_refused', id: null, reason: 'I cannot save that right now.' });
  });

  // Each replaces the first match in its line.
  test.each([
    [LIST, '"id":41', '"id":-1'],
    [LIST, '"title":"what should i pack for korea",', ''],
    [LIST, '"present":false', '"present":0'],
    [LIST, '"day"', '"x":1,"day"'],
    [LIST, '"total":118', '"total":null'],
    [LIST, '"total":118', '"total":1.5'],
    [LIST, '"total":118', '"total":118,"has_more":true'],
    [LIST, ',"total":118', ''],
    [LIST, '{"id"', 'null,{"id"'],
    [AFTER_A_DELETE, '{"kind":"one","id":41,"title":"what should i pack for korea"}', 'null'],
    [AFTER_A_DELETE, '"kind":"one",', ''],
    [AFTER_A_DELETE, '"kind":"one"', '"kind":"all"'],
    [AFTER_ALL, '"kind":"all"', '"kind":"one"'],
    [AFTER_ALL, '"kind":"all"', '"kind":"some"'],
    [AFTER_ALL, '"count":118', '"count":-1'],
    [AFTER_ALL, '"count":118', '"count":118,"id":41'],
    [AFTER_ALL, ',"count":118', ''],
    [AFTER_A_DELETE, '"id":41,', ''],
    [AFTER_A_DELETE, '"id":41', '"x":1,"id":41'],
    [OPENED, '"id":41', '"id":"41"'],
    [OPENED, '"asked":"what should i pack for korea"', '"asked":null'],
    [OPENED, '"replied":"A warm coat, sir."', '"replied":1'],
    [OPENED, '"asked"', '"x":1,"asked"'],
    [OPENED, ',"has_more":true', ''],
    [REFUSED, '"id":41', '"id":null'],
    [REFUSED, '"id":41', '"id":"41"'],
    [ALL_REFUSED, '"reason"', '"x":1,"reason"'],
    [ALL_REFUSED, ',"reason":"I cannot save that right now."', ''],
    [REFUSED, '"That conversation is gone."', 'null'],
  ])('%s with %s replaced by %s is ignored', (line, from, to) => {
    const changed = line.replace(from, to);
    expect(changed).not.toBe(line);
    expect(parseToOrb(changed)).toBeNull();
  });

  const text = (count: number) => '🍎'.repeat(count);
  const row = (changes: object = {}) => ({ id: 1, title: 'x', day: 'Today', time: '1:30 PM', present: false, ...changes });
  const list = (rows: readonly object[], changes: object = {}) => JSON.stringify({ type: 'show_conversations', conversations: rows, total: rows.length, ...changes });
  const opened = (exchanges: readonly object[]) => JSON.stringify({ type: 'show_conversation', id: 1, exchanges, has_more: true });
  const refused = (reason: string) => JSON.stringify({ type: 'conversation_refused', id: 1, reason });
  const many = (count: number, one: object) => Array.from({ length: count }, () => one);

  // The ticket sets 50 conversations and 30 exchanges; the other limits are those of `orb_protocol`.
  test.each([
    ['50 conversations', list(many(50, row())), true],
    ['51 conversations', list(many(51, row())), false],
    ['a title of 120', list([row(), row({ title: text(120) })]), true],
    ['a title of 121', list([row(), row({ title: text(121) })]), false],
    ['a total of the 2 that are sent', list([row(), row()], { total: 2 }), true],
    ['a total of 1 with 2 sent', list([row(), row()], { total: 1 }), false],
    ['the highest total', list([], { total: 4_294_967_295 }), true],
    ['a total over it', list([], { total: 4_294_967_296 }), false],
    ['1 removed at once', list([], { removed: { kind: 'all', count: 1 } }), true],
    ['0 removed at once', list([], { removed: { kind: 'all', count: 0 } }), false],
    ['the highest count', list([], { removed: { kind: 'all', count: 4_294_967_295 } }), true],
    ['a count over it', list([], { removed: { kind: 'all', count: 4_294_967_296 } }), false],
    ['a removed title of 120', list([], { removed: { kind: 'one', id: 1, title: text(120) } }), true],
    ['a removed title of 121', list([], { removed: { kind: 'one', id: 1, title: text(121) } }), false],
    ['a day of 40', list([row({ day: text(40) })]), true],
    ['a day of 41', list([row({ day: text(41) })]), false],
    ['a time of 40', list([row({ time: text(40) })]), true],
    ['a time of 41', list([row({ time: text(41) })]), false],
    ['30 exchanges', opened(many(30, { asked: 'x' })), true],
    ['31 exchanges', opened(many(31, { asked: 'x' })), false],
    ['a question of 1,000', opened([{ asked: text(1000) }]), true],
    ['a question of 1,001', opened([{ asked: text(1001) }]), false],
    ['a reply of 4,000', opened([{ replied: text(4000) }]), true],
    ['a reply of 4,001', opened([{ replied: text(4001) }]), false],
    ['a reason of 120', refused(text(120)), true],
    ['a reason of 121', refused(text(121)), false],
  ])('%s: %#', (_, line, isRead) => {
    expect(parseToOrb(line) !== null).toBe(isRead);
  });
});

describe('the alerts', () => {
  // The example of speaks-first 07, word for word: the contract with Jarvis.
  const TICKET_ALERTS = `{"type":"show_alerts",
 "alerts":[{"kind":"event","text":"Dentist, 2:00 PM","day":"Today","time":"1:30 PM","new":true}],
 "has_more":false}`;

  test("the ticket's examples parse", () => {
    expect(parseToOrb(TICKET_ALERTS)).toEqual({
      type: 'show_alerts',
      panel: { alerts: [{ kind: 'event', text: 'Dentist, 2:00 PM', day: 'Today', time: '1:30 PM', isNew: true }], hasMore: false },
    });
    expect(parseToOrb('{"type":"alerts_unseen","count":2}')).toEqual({ type: 'alerts_unseen', count: 2 });
  });

  // Each replaces the first match in the ticket's example.
  test.each([
    ['"kind":"event",', ''],
    ['"kind":"event"', '"kind":"Event"'],
    ['"kind":"event"', '"kind":"warning"'],
    ['"kind":"event"', '"id":1,"kind":"event"'],
    ['"text":"Dentist, 2:00 PM",', ''],
    ['"text":"Dentist, 2:00 PM"', '"text":null'],
    ['"day":"Today",', ''],
    ['"day":"Today"', '"day":29'],
    ['"time":"1:30 PM",', ''],
    ['"time":"1:30 PM"', '"time":1330'],
    [',"new":true', ''],
    ['"new":true', '"new":1'],
    ['{"kind"', 'null,{"kind"'],
    ['"alerts":[', '"alerts":{},"x":['],
    ['"alerts":', '"total":1,"alerts":'],
    [',\n "has_more":false', ''],
    ['"has_more":false', '"has_more":0'],
  ])('with %s replaced by %s it is ignored', (from, to) => {
    const line = TICKET_ALERTS.replace(from, to);
    expect(line).not.toBe(TICKET_ALERTS);
    expect(parseToOrb(line)).toBeNull();
  });

  const text = (count: number) => '🍎'.repeat(count);
  const alert = (changes: object = {}) => ({ kind: 'notice', text: 'x', day: 'Today', time: '1:30 PM', new: false, ...changes });
  const alerts = (list: readonly object[]) => JSON.stringify({ type: 'show_alerts', alerts: list, has_more: true });
  /** Alerts whose second one has these changes. */
  const second = (changes: object) => alerts([alert(), alert(changes)]);
  const many = (count: number) => alerts(Array.from({ length: count }, () => alert()));
  const unseen = (changes: object) => JSON.stringify({ type: 'alerts_unseen', count: 1, ...changes });

  // The ticket sets 50 alerts, 200 characters and 99; a day and a time are as long as the activity's.
  test.each([
    ['no alerts', many(0), true],
    ['50 alerts', many(50), true],
    ['51 alerts', many(51), false],
    ...['event', 'summary', 'timer', 'notice'].map((kind) => [`a kind of ${kind}`, second({ kind }), true] as const),
    ['a text of 200', second({ text: text(200) }), true],
    ['a text of 201', second({ text: text(201) }), false],
    ['a day of 40', second({ day: text(40) }), true],
    ['a day of 41', second({ day: text(41) }), false],
    ['a time of 40', second({ time: text(40) }), true],
    ['a time of 41', second({ time: text(41) }), false],
    ['none not seen', unseen({ count: 0 }), true],
    ['99 not seen', unseen({ count: 99 }), true],
    ['100 not seen', unseen({ count: 100 }), false],
    ['-1 not seen', unseen({ count: -1 }), false],
    ['one and a half not seen', unseen({ count: 1.5 }), false],
    ['a number in words', unseen({ count: '2' }), false],
    ['no number', unseen({ count: undefined }), false],
    ['a number with more', unseen({ new: 1 }), false],
    ['the alerts by name', '{"type":"show_panel","panel":"alerts"}', false],
  ] as const)('%s', (_, line, accepted) => {
    expect(parseToOrb(line) !== null).toBe(accepted);
  });
});

describe('a month', () => {
  // The same lines as DECEMBER and REFUSED in crates/orb-protocol/tests/month_panel_tests.rs.
  const DECEMBER =
    '{"type":"show_month","month":"2026-12","title":"December 2026","previous":"2026-11","next":"2027-01","blanks":1,"known_days":31,"days":[{"label":"Tuesday 1 December","today":false,"total":0,"events":[]},{"label":"Wednesday 2 December","today":false,"total":1,"events":[{"time":"2:00 PM to 3:00 PM","title":"Dentist","next":false}]},{"label":"Thursday 3 December","today":false,"total":0,"events":[]},{"label":"Friday 4 December","today":false,"total":0,"events":[]},{"label":"Saturday 5 December","today":false,"total":0,"events":[]},{"label":"Sunday 6 December","today":false,"total":0,"events":[]},{"label":"Monday 7 December","today":false,"total":0,"events":[]},{"label":"Tuesday 8 December","today":false,"total":0,"events":[]},{"label":"Wednesday 9 December","today":false,"total":0,"events":[]},{"label":"Thursday 10 December","today":false,"total":0,"events":[]},{"label":"Friday 11 December","today":false,"total":0,"events":[]},{"label":"Saturday 12 December","today":false,"total":0,"events":[]},{"label":"Sunday 13 December","today":false,"total":0,"events":[]},{"label":"Monday 14 December","today":false,"total":0,"events":[]},{"label":"Tuesday 15 December","today":false,"total":0,"events":[]},{"label":"Wednesday 16 December","today":false,"total":0,"events":[]},{"label":"Thursday 17 December","today":false,"total":0,"events":[]},{"label":"Friday 18 December","today":false,"total":0,"events":[]},{"label":"Saturday 19 December","today":false,"total":0,"events":[]},{"label":"Sunday 20 December","today":false,"total":0,"events":[]},{"label":"Monday 21 December","today":false,"total":0,"events":[]},{"label":"Tuesday 22 December","today":false,"total":0,"events":[]},{"label":"Wednesday 23 December","today":false,"total":0,"events":[]},{"label":"Thursday 24 December","today":false,"total":0,"events":[]},{"label":"Friday 25 December","today":false,"total":0,"events":[]},{"label":"Saturday 26 December","today":false,"total":0,"events":[]},{"label":"Sunday 27 December","today":false,"total":0,"events":[]},{"label":"Monday 28 December","today":false,"total":0,"events":[]},{"label":"Tuesday 29 December","today":false,"total":0,"events":[]},{"label":"Wednesday 30 December","today":false,"total":0,"events":[]},{"label":"Thursday 31 December","today":false,"total":0,"events":[]}]}';
  const REFUSED = '{"type":"month_refused","month":"2027-01","reason":"I can\'t reach your calendar."}';

  test('the wire example parses', () => {
    const message = parseToOrb(DECEMBER);
    if (message?.type !== 'show_month') {
      throw new Error('the example is no month');
    }
    const { days, ...rest } = message.panel;
    expect(rest).toEqual({ month: '2026-12', title: 'December 2026', previous: '2026-11', next: '2027-01', blanks: 1, knownDays: 31 });
    expect(days).toHaveLength(31);
    expect([days[0], days[1]]).toEqual([
      { label: 'Tuesday 1 December', today: false, total: 0, events: [] },
      { label: 'Wednesday 2 December', today: false, total: 1, events: [{ time: '2:00 PM to 3:00 PM', title: 'Dentist', place: null, next: false }] },
    ]);
  });

  test('the end of what can be opened leaves its month out', () => {
    expect(parseToOrb(DECEMBER.replace('"previous":"2026-11","next":"2027-01",', ''))).toMatchObject({ panel: { previous: null, next: null } });
  });

  test('a refusal says which month and why', () => {
    expect(parseToOrb(REFUSED)).toEqual({ type: 'month_refused', month: '2027-01', reason: "I can't reach your calendar." });
  });

  // Each replaces the first match in the valid line.
  test.each([
    ['"previous":"2026-11"', '"previous":null'],
    ['"next":"2027-01"', '"next":null'],
    ['"next":"2027-01"', '"next":"2027-13"'],
    ['"month":"2026-12",', ''],
    ['"title":"December 2026",', ''],
    ['"blanks":1', '"blanks":7'],
    ['"blanks":1', '"blanks":-1'],
    ['"blanks":1', '"blanks":1,"extra":1'],
    ['"known_days":31,', ''],
    ['"known_days":31', '"known_days":30.5'],
    ['"today":false,', ''],
    ['"today":false', '"today":null'],
    ['"total":0,', ''],
    ['"total":0', '"total":4294967296'],
    ['"events":[]', '"events":[],"extra":1'],
    ['"events":[]', '"events":null'],
    ['{"label":"Tuesday 1 December"', 'null,{"label":"Tuesday 1 December"'],
    ['"title":"Dentist"', '"title":"Dentist","place":"Gurney Plaza"'],
  ])('with %s replaced by %s it is ignored', (from, to) => {
    const line = DECEMBER.replace(from, to);
    expect(line).not.toBe(DECEMBER);
    expect(parseToOrb(line)).toBeNull();
  });

  test.each([
    ['1970-01', true],
    ['2028-02', true],
    ['9999-12', true],
    ['1969-12', false],
    ['10000-01', false],
    ['2026-00', false],
    ['2026-13', false],
    ['2026-1', false],
    ['2026-001', false],
    ['026-01', false],
    ['+026-01', false],
    ['2026-+1', false],
    ['2026/01', false],
    ['202601', false],
    ['2026-01-01', false],
    [' 2026-01', false],
    ['2026-01 ', false],
    ['2026-01\\n', false],
    ['December', false],
    ['', false],
  ])('%j names a month: %s', (month, isMonth) => {
    expect(parseToOrb(`{"type":"month_refused","month":"${month}","reason":""}`) !== null).toBe(isMonth);
  });

  const text = (count: number) => '\u{1f600}'.repeat(count);
  const event = (changes: object = {}) => ({ time: 'All day', title: 'Busy', next: false, ...changes });
  const day = (changes: object = {}) => ({ label: 'A day', today: false, total: 0, events: [], ...changes });
  /** A month of `count` empty days, all of them read. */
  const month = (count: number, changes: object = {}) =>
    JSON.stringify({ type: 'show_month', month: '2026-12', title: 'T', blanks: 0, known_days: count, days: Array.from({ length: count }, () => day()), ...changes });
  /** One with `changes` made to its second day. */
  const second = (changes: object) => month(31, { days: Array.from({ length: 31 }, (_, index) => (index === 1 ? day(changes) : day())) });

  // The limits of crates/orb-protocol at their edges, as literals (calendar 08).
  test.each([
    ['27 days', month(27), false],
    ['28 days', month(28), true],
    ['31 days', month(31), true],
    ['32 days', month(32), false],
    ['6 blanks', month(31, { blanks: 6 }), true],
    ['7 blanks', month(31, { blanks: 7 }), false],
    ['no day read', month(31, { known_days: 0 }), true],
    ['more days read than there are', month(31, { known_days: 32 }), false],
    ['a title of 40', month(31, { title: text(40) }), true],
    ['a title of 41', month(31, { title: text(41) }), false],
    ['a label of 40', second({ label: text(40) }), true],
    ['a label of 41', second({ label: text(41) }), false],
    ['8 events on a day', second({ total: 100, events: Array.from({ length: 8 }, () => event()) }), true],
    ['9 events on a day', second({ total: 100, events: Array.from({ length: 9 }, () => event()) }), false],
    ['a total of the events sent', second({ total: 2, events: [event(), event()] }), true],
    ['a total of fewer', second({ total: 1, events: [event(), event()] }), false],
    ['a total of a whole u32', second({ total: 2 ** 32 - 1 }), true],
    ['a time of 40 and a title of 120', second({ total: 1, events: [event({ time: text(40), title: text(120) })] }), true],
    ['a time of 41', second({ total: 1, events: [event({ time: text(41) })] }), false],
    ['an event title of 121', second({ total: 1, events: [event({ title: text(121) })] }), false],
    ['one event that comes next', second({ total: 1, events: [event({ next: true })] }), true],
    ['two events that come next', second({ total: 2, events: [event({ next: true }), event({ next: true })] }), false],
    ['a reason of 120', JSON.stringify({ type: 'month_refused', month: '2027-01', reason: text(120) }), true],
    ['a reason of 121', JSON.stringify({ type: 'month_refused', month: '2027-01', reason: text(121) }), false],
  ])('%s', (_, line, isValid) => {
    expect(parseToOrb(line) !== null).toBe(isValid);
  });
});
