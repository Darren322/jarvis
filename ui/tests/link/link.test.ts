import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { ANSWER_WAIT, REFUSAL_TIME, shownBoard } from '../../src/link/board';
import { CAMERA_URL, cameraUrl, JARVIS_PORT, JARVIS_URL, JarvisLink, PICTURE_URL, pictureUrls, RECONNECT_DELAY } from '../../src/link/link';
import { latest, socketFactory } from './fakeSocket';
import { DECEMBER, FEBRUARY, JANUARY, monthLine } from './months';

const TAP = '{"type":"tap"}';
const PANEL_CLOSED = '{"type":"panel_closed"}';
const PANEL_TOUCHED = '{"type":"panel_touched"}';
const SHOW_STATS = '{"type":"show_panel","panel":"stats"}';
const HIDE_PANEL = '{"type":"hide_panel"}';
const STATS =
  '{"type":"stats","cpu_percent":12.5,"temperature_c":55.0,"ram_used_bytes":2,"ram_total_bytes":8,"llama":"up","bge":"down"}';
const READING = { cpuPercent: 12.5, temperatureC: 55, ramUsedBytes: 2, ramTotalBytes: 8, storage: null, llama: 'up', bge: 'down', backup: null, disk: null };

function connectedLink() {
  const factory = socketFactory();
  const link = new JarvisLink({ createSocket: factory.create });
  link.start();
  latest(factory.sockets).open();
  return { link, ...factory };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe('the camera URL', () => {
  test.each([
    // [WebSocket URL, camera URL]
    ['ws://127.0.0.1:8765/', 'http://127.0.0.1:8765/camera'],
    ['ws://localhost:9000/', 'http://localhost:9000/camera'],
    ['ws://127.0.0.1:8765', 'http://127.0.0.1:8765/camera'],
    ['wss://jarvis.local:443/', 'https://jarvis.local/camera'],
  ])('%s gives %s: the same host and port as the WebSocket', (socketUrl, expected) => {
    expect(cameraUrl(socketUrl)).toBe(expected);
  });

  test('the default is the default WebSocket host and port', () => {
    expect(CAMERA_URL).toBe('http://127.0.0.1:8765/camera');
    expect(new JarvisLink().cameraUrl).toBe(CAMERA_URL);
  });

  test('a link to another WebSocket shows the camera from there', () => {
    expect(new JarvisLink({ url: 'ws://localhost:9000/' }).cameraUrl).toBe('http://localhost:9000/camera');
  });
});

describe('where the pictures of a search come from', () => {
  test.each([
    ['ws://127.0.0.1:8765/', 'http://127.0.0.1:8765/picture/1767100000000/3'],
    ['wss://jarvis.local:443/', 'https://jarvis.local/picture/1767100000000/3'],
  ])('%s gives %s: the same host and port as the WebSocket', (socketUrl, expected) => {
    expect(pictureUrls(socketUrl)(1_767_100_000_000, 3)).toBe(expected);
  });

  test('a link asks its own Jarvis', () => {
    expect(PICTURE_URL(1, 0)).toBe('http://127.0.0.1:8765/picture/1/0');
    expect(new JarvisLink({ url: 'ws://localhost:9000/' }).pictureUrl(1, 0)).toBe('http://localhost:9000/picture/1/0');
  });
});

describe('connecting', () => {
  test('the link connects to 127.0.0.1 on the Rust default port 8765', () => {
    expect(JARVIS_PORT).toBe(8765);
    expect(JARVIS_URL).toBe('ws://127.0.0.1:8765/');
    const { create, sockets } = socketFactory();
    new JarvisLink({ createSocket: create }).start();
    expect(sockets.map((socket) => socket.url)).toEqual(['ws://127.0.0.1:8765/']);
  });

  test('the link is offline until the socket opens, then idle and silent', () => {
    const { create, sockets } = socketFactory();
    const link = new JarvisLink({ createSocket: create });
    expect(link.display).toEqual({ kind: 'offline' });
    link.start();
    expect(link.status).toBe('connecting');
    expect(link.display).toEqual({ kind: 'offline' });
    latest(sockets).open();
    expect(link.status).toBe('connected');
    expect(link.display).toEqual({ kind: 'online', state: 'idle', level: 0 });
  });

  test('starting twice opens one socket', () => {
    const { create, sockets } = socketFactory();
    const link = new JarvisLink({ createSocket: create });
    link.start();
    link.start();
    expect(sockets).toHaveLength(1);
  });
});

describe('messages', () => {
  test('a state message changes the display', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive('{"type":"state","state":"thinking"}');
    expect(link.display).toEqual({ kind: 'online', state: 'thinking', level: 0 });
  });

  test.each([
    // [level sent, level shown]
    [-0.01, 0],
    [0, 0],
    [0.25, 0.25],
    [1, 1],
    [1.01, 1],
  ])('a mic level of %d while listening shows as %d', (sent, shown) => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive('{"type":"state","state":"listening"}');
    socket.receive(JSON.stringify({ type: 'level', level: sent, source: 'mic' }));
    expect(link.display).toEqual({ kind: 'online', state: 'listening', level: shown });
  });

  test.each([
    // [state, source, counts]
    ['listening', 'mic', true],
    ['listening', 'speech', false],
    ['speaking', 'speech', true],
    ['speaking', 'mic', false],
    ['idle', 'mic', false],
    ['thinking', 'speech', false],
  ] as const)('a %s orb %s a %s level', (state, source, counts) => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(JSON.stringify({ type: 'state', state }));
    socket.receive(JSON.stringify({ type: 'level', level: 0.5, source }));
    expect(link.display).toEqual({ kind: 'online', state, level: counts ? 0.5 : 0 });
  });

  test('a state change resets the level', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive('{"type":"state","state":"speaking"}');
    socket.receive('{"type":"level","level":0.7,"source":"speech"}');
    socket.receive('{"type":"state","state":"idle"}');
    expect(link.display).toEqual({ kind: 'online', state: 'idle', level: 0 });
  });

  test('malformed and unknown messages are ignored and the connection stays open', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive('{"type":"state","state":"speaking"}');
    const before = link.display;
    for (const message of [
      'not json',
      '',
      '[]',
      'null',
      '42',
      '{}',
      '{"type":"show_panel","panel":"weather"}',
      '{"type":"hide_panel","panel":"stats"}',
      '{"type":"stats","cpu":12}',
      STATS.replace('12.5', '100.01'),
      '{"type":"state","state":"dancing"}',
      '{"type":"state"}',
      '{"type":"state","state":"idle","extra":1}',
      '{"type":"level","level":"loud","source":"speech"}',
      '{"type":"level","level":null,"source":"speech"}',
      '{"type":"level","level":0.5,"source":"radio"}',
      '{"type":"level","level":0.5}',
      '{"type":"tap"}',
      new ArrayBuffer(4),
    ]) {
      socket.receive(message);
    }
    expect(link.display).toBe(before);
    expect(link.shownPanel).toBeNull();
    expect(link.status).toBe('connected');
    expect(socket.closeCalls).toBe(0);
    expect(sockets).toHaveLength(1);
    socket.receive('{"type":"level","level":0.4,"source":"speech"}');
    expect(link.display).toEqual({ kind: 'online', state: 'speaking', level: 0.4 });
  });
});

describe('the Panel', () => {
  test('Panel messages reach the Panel and leave the display alone', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive('{"type":"state","state":"speaking"}');
    const display = link.display;
    expect([link.shownPanel, link.stats]).toEqual([null, null]);
    socket.receive(SHOW_STATS);
    expect([link.shownPanel, link.stats]).toEqual(['stats', null]);
    socket.receive(STATS);
    expect([link.shownPanel, link.stats]).toEqual(['stats', READING]);
    socket.receive(HIDE_PANEL);
    expect([link.shownPanel, link.stats]).toEqual([null, null]);
    expect(link.display).toBe(display);
  });

  test('a built Panel reaches the Panel with its parts, and readings feed its gauges', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive('{"type":"show_built_panel","title":"Pi","parts":[{"kind":"gauge","source":"cpu"}]}');
    expect([link.shownPanel, link.builtPanel, link.stats]).toEqual([
      'built',
      { title: 'Pi', parts: [{ kind: 'gauge', source: 'cpu' }] },
      null,
    ]);
    socket.receive(STATS);
    expect(link.stats).toEqual(READING);
    socket.receive(SHOW_STATS);
    expect([link.shownPanel, link.builtPanel, link.stats]).toEqual(['stats', null, null]);
  });

  test('the answers reach the Panel, until another Panel opens, and end the wait for them', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    link.openPanel('activity');
    socket.receive('{"type":"show_activity","today":{"answers":0,"failed":0},"answers":[]}');
    expect([link.shownPanel, link.openingPanel, link.activityPanel]).toEqual([
      'activity',
      null,
      { today: { answers: 0, failed: 0, averageMs: null }, answers: [] },
    ]);
    socket.receive(SHOW_STATS);
    expect([link.shownPanel, link.activityPanel]).toEqual(['stats', null]);
  });

  test('the calendar reaches the Panel with its events, until another Panel opens', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(
      '{"type":"show_calendar","view":"list","title":"Today","days":[{"label":"Today","events":[{"time":"All day","title":"Busy","next":true}]}],"has_more":false}',
    );
    expect([link.shownPanel, link.calendarPanel]).toEqual([
      'calendar',
      {
        view: 'list',
        title: 'Today',
        days: [{ label: 'Today', events: [{ time: 'All day', title: 'Busy', place: null, next: true }] }],
        hasMore: false,
      },
    ]);
    socket.receive(SHOW_STATS);
    expect([link.shownPanel, link.calendarPanel]).toEqual(['stats', null]);
  });

  test('the board reaches the Panel with its cards, until another Panel opens', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(
      '{"type":"show_board","as_of":"Files of today","todo":{"total":1,"cards":[{"id":"panel-touch","area":"Planned","title":"Touching the Panels","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":0,"cards":[]},"bin":{"total":0,"cards":[]}}',
    );
    const empty = { total: 0, cards: [] };
    const card = { id: 'panel-touch', area: 'Planned', title: 'Touching the Panels', note: null, goal: null, checks: [], met: 0, total: 0 };
    expect([link.shownPanel, link.boardView?.sent]).toEqual([
      'board',
      { asOf: 'Files of today', todo: { total: 1, cards: [card] }, doing: empty, waiting: empty, done: empty, bin: empty },
    ]);
    socket.receive(SHOW_STATS);
    expect([link.shownPanel, link.boardView]).toEqual(['stats', null]);
  });

  test('a dropped connection hides the Panel and drops the reading', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(SHOW_STATS);
    latest(sockets).receive(STATS);
    latest(sockets).fail();
    expect([link.shownPanel, link.stats]).toEqual([null, null]);
  });

  test('stop hides the Panel', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(SHOW_STATS);
    link.stop();
    expect(link.shownPanel).toBeNull();
  });

  test('each Panel change notifies subscribers once', () => {
    const { link, sockets } = connectedLink();
    const listener = vi.fn();
    link.subscribePanel(listener);
    const socket = latest(sockets);
    socket.receive(SHOW_STATS);
    expect(listener).toHaveBeenCalledTimes(1);
    socket.receive(STATS);
    socket.receive(STATS);
    expect(listener).toHaveBeenCalledTimes(3);
    socket.receive(HIDE_PANEL);
    expect(listener).toHaveBeenCalledTimes(4);
  });

  test('state and level messages, dropped readings and repeats never notify Panel subscribers', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    const listener = vi.fn();
    link.subscribePanel(listener);
    socket.receive(STATS);
    socket.receive(HIDE_PANEL);
    socket.receive(SHOW_STATS);
    listener.mockClear();
    socket.receive(SHOW_STATS);
    for (const state of ['listening', 'speaking']) {
      socket.receive(JSON.stringify({ type: 'state', state }));
      for (let index = 1; index <= 100; index += 1) {
        socket.receive(JSON.stringify({ type: 'level', level: index / 100, source: 'speech' }));
      }
    }
    expect(listener).not.toHaveBeenCalled();
  });

  test('an unsubscribed listener hears nothing more', () => {
    const { link, sockets } = connectedLink();
    const listener = vi.fn();
    const unsubscribe = link.subscribePanel(listener);
    unsubscribe();
    latest(sockets).receive(SHOW_STATS);
    expect(listener).not.toHaveBeenCalled();
  });

  test('closing the Panel sends exactly one PanelClosed and hides it here', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(SHOW_STATS);
    socket.receive(STATS);
    const listener = vi.fn();
    link.subscribePanel(listener);
    expect(link.closePanel()).toBe(true);
    expect(socket.sent).toEqual([PANEL_CLOSED]);
    expect([link.shownPanel, link.stats]).toEqual([null, null]);
    expect(listener).toHaveBeenCalledTimes(1);
    // A second close finds no Panel and sends nothing.
    expect(link.closePanel()).toBe(false);
    expect(socket.sent).toEqual([PANEL_CLOSED]);
  });

  test('closing with no Panel shown sends nothing', () => {
    const { link, sockets } = connectedLink();
    expect(link.closePanel()).toBe(false);
    expect(latest(sockets).sent).toEqual([]);
  });

  test('closing before the first Panel has come takes back what was asked for', () => {
    const { link, sockets } = connectedLink();
    link.openPanel('calendar');
    const listener = vi.fn();
    link.subscribePanel(listener);
    expect(link.closePanel()).toBe(true);
    expect(latest(sockets).sent).toEqual(['{"type":"open_panel","panel":"calendar"}', PANEL_CLOSED]);
    expect([link.openingPanel, listener.mock.calls.length]).toEqual([null, 1]);
    expect(link.closePanel()).toBe(false);
  });

  test('touching the Panel sends one PanelTouched and changes nothing on the screen', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(SHOW_STATS);
    socket.receive(STATS);
    const before = link.stats;
    const listener = vi.fn();
    link.subscribePanel(listener);
    expect(link.touchPanel()).toBe(true);
    expect(socket.sent).toEqual([PANEL_TOUCHED]);
    expect([link.shownPanel, link.stats]).toEqual(['stats', before]);
    expect(listener).not.toHaveBeenCalled();
  });

  test('touching with no Panel shown, or offline, sends nothing', () => {
    const { link, sockets } = connectedLink();
    expect(link.touchPanel()).toBe(false);
    expect(latest(sockets).sent).toEqual([]);
    latest(sockets).receive(SHOW_STATS);
    latest(sockets).fail();
    expect(link.touchPanel()).toBe(false);
    expect(latest(sockets).sent).toEqual([]);
  });

  test('a Panel sends at most one PanelTouched a second, but its first touch always goes', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(SHOW_STATS);
    link.touchPanel();
    vi.advanceTimersByTime(999);
    // A reading does not start the second again.
    socket.receive(STATS);
    expect(link.touchPanel()).toBe(false);
    vi.advanceTimersByTime(1);
    expect(link.touchPanel()).toBe(true);
    expect(socket.sent).toEqual([PANEL_TOUCHED, PANEL_TOUCHED]);
    socket.receive('{"type":"show_panel","panel":"camera"}');
    expect(link.touchPanel()).toBe(true);
    expect(socket.sent).toHaveLength(3);
  });

  test('a reading after a local close is dropped until Jarvis shows the Panel again', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(SHOW_STATS);
    link.closePanel();
    socket.receive(STATS);
    expect([link.shownPanel, link.stats]).toEqual([null, null]);
  });

  test('a Tap while the Panel shows sends one Tap and leaves the Panel open', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(SHOW_STATS);
    expect(link.tap()).toBe(true);
    expect(latest(sockets).sent).toEqual([TAP]);
    expect(link.shownPanel).toBe('stats');
  });
});

describe('taps', () => {
  test('a tap while connected sends exactly one Tap', () => {
    const { link, sockets } = connectedLink();
    expect(link.tap()).toBe(true);
    expect(latest(sockets).sent).toEqual([TAP]);
  });

  test('a tap while connecting sends nothing', () => {
    const { create, sockets } = socketFactory();
    const link = new JarvisLink({ createSocket: create });
    link.start();
    expect(link.tap()).toBe(false);
    expect(latest(sockets).sent).toEqual([]);
  });

  test('a tap while offline sends nothing', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.fail();
    expect(link.status).toBe('offline');
    expect(link.tap()).toBe(false);
    expect(socket.sent).toEqual([]);
  });

  test('a tap before start sends nothing', () => {
    expect(new JarvisLink({ createSocket: socketFactory().create }).tap()).toBe(false);
  });
});

describe('reconnecting', () => {
  test('after a disconnect the display is offline at once', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive('{"type":"state","state":"thinking"}');
    latest(sockets).fail();
    expect(link.display).toEqual({ kind: 'offline' });
  });

  test('the next attempt starts after exactly RECONNECT_DELAY, and attempts continue', () => {
    const { sockets } = connectedLink();
    for (let attempt = 1; attempt <= 3; attempt += 1) {
      latest(sockets).fail();
      vi.advanceTimersByTime(RECONNECT_DELAY - 1);
      expect(sockets).toHaveLength(attempt);
      vi.advanceTimersByTime(1);
      expect(sockets).toHaveLength(attempt + 1);
    }
  });

  test('a connection that never opens is retried after RECONNECT_DELAY', () => {
    const { create, sockets } = socketFactory();
    const link = new JarvisLink({ createSocket: create });
    link.start();
    latest(sockets).fail();
    expect(link.status).toBe('offline');
    vi.advanceTimersByTime(RECONNECT_DELAY);
    expect(sockets).toHaveLength(2);
    latest(sockets).open();
    expect(link.status).toBe('connected');
  });

  test('a socket that cannot be created is retried after RECONNECT_DELAY', () => {
    let calls = 0;
    const link = new JarvisLink({
      createSocket: () => {
        calls += 1;
        throw new SyntaxError('bad url');
      },
    });
    link.start();
    expect(link.status).toBe('offline');
    vi.advanceTimersByTime(RECONNECT_DELAY);
    expect(calls).toBe(2);
    link.stop();
  });

  test('the reconnect timer is the only timer', () => {
    const { sockets } = connectedLink();
    expect(vi.getTimerCount()).toBe(0);
    latest(sockets).fail();
    expect(vi.getTimerCount()).toBe(1);
  });

  test('stop closes the socket and cancels the reconnect', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    link.stop();
    expect(socket.closeCalls).toBe(1);
    expect(link.display).toEqual({ kind: 'offline' });
    expect(vi.getTimerCount()).toBe(0);
    socket.fail();
    vi.advanceTimersByTime(RECONNECT_DELAY * 3);
    expect(sockets).toHaveLength(1);
  });

  test('a stopped link can start again', () => {
    const { link, sockets } = connectedLink();
    link.stop();
    link.start();
    expect(sockets).toHaveLength(2);
  });
});

describe('timers', () => {
  const TIMERS =
    '{"type":"timers","timers":[{"id":3,"label":"Time to sleep","ends_at_ms":1763830800000,"state":"running"},{"id":4,"ends_at_ms":5,"state":"pending"}]}';

  test('no timers until the first timers message, which keeps its rows and the UI clock at arrival', () => {
    vi.setSystemTime(1_763_829_000_000);
    const { link, sockets } = connectedLink();
    expect(link.shownTimers).toEqual({ timers: [], receivedAtMs: 0 });
    latest(sockets).receive(TIMERS);
    expect(link.shownTimers).toEqual({
      timers: [
        { id: 3, label: 'Time to sleep', endsAtMs: 1763830800000, state: 'running' },
        { id: 4, label: null, endsAtMs: 5, state: 'pending' },
      ],
      receivedAtMs: 1_763_829_000_000,
    });
    latest(sockets).receive('{"type":"timers","timers":[]}');
    expect(link.shownTimers.timers).toEqual([]);
  });

  test('a timers message notifies timer subscribers once and Panel subscribers never; other messages never notify timer subscribers', () => {
    const { link, sockets } = connectedLink();
    let timerCalls = 0;
    let panelCalls = 0;
    link.subscribeTimers(() => (timerCalls += 1));
    link.subscribePanel(() => (panelCalls += 1));
    latest(sockets).receive(TIMERS);
    expect([timerCalls, panelCalls]).toEqual([1, 0]);
    latest(sockets).receive(SHOW_STATS);
    latest(sockets).receive(STATS);
    latest(sockets).receive('{"type":"state","state":"thinking"}');
    latest(sockets).receive('{"type":"timers","timers":[{"id":1,"ends_at_ms":2,"state":"cancelled"}]}');
    expect(timerCalls).toBe(1);
    expect(link.shownTimers.timers).toHaveLength(2);
  });

  test('a dropped connection clears the timers once; Jarvis sends them again on connect', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(TIMERS);
    let calls = 0;
    link.subscribeTimers(() => (calls += 1));
    latest(sockets).fail();
    expect(link.shownTimers.timers).toEqual([]);
    expect(calls).toBe(1);
  });

  test('each answer sends exactly one message with the id, as the Rust side expects', () => {
    const { link, sockets } = connectedLink();
    expect(link.confirmTimer(3)).toBe(true);
    expect(link.rejectTimer(4)).toBe(true);
    expect(link.cancelTimer(5)).toBe(true);
    expect(latest(sockets).sent).toEqual([
      '{"type":"confirm_timer","id":3}',
      '{"type":"reject_timer","id":4}',
      '{"type":"cancel_timer","id":5}',
    ]);
  });

  test('an answer while connecting or offline sends nothing', () => {
    const { create, sockets } = socketFactory();
    const link = new JarvisLink({ createSocket: create });
    link.start();
    const answers = () => [link.confirmTimer(3), link.rejectTimer(3), link.cancelTimer(3)];
    expect(answers()).toEqual([false, false, false]);
    latest(sockets).open();
    latest(sockets).fail();
    expect(answers()).toEqual([false, false, false]);
    expect(latest(sockets).sent).toEqual([]);
    link.stop();
  });
});

describe('the wake word', () => {
  const status = (name: string) => `{"type":"wake_word","status":"${name}"}`;
  const known = (name: string, isWaiting = false) => ({ kind: 'known', status: name, isWaiting });

  test('nothing is known until Jarvis says it, and then the last status holds', () => {
    const { link, sockets } = connectedLink();
    expect(link.wakeWord).toBeNull();
    for (const name of ['on', 'failed', 'off']) {
      latest(sockets).receive(status(name));
      expect(link.wakeWord).toEqual(known(name));
    }
    latest(sockets).receive(status('broken'));
    expect(link.wakeWord).toEqual(known('off'));
  });

  test.each([true, false])('asking for %s sends exactly that, and the status waits as it is', (on) => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(status('failed'));
    expect(link.setWakeWord(on)).toBe(true);
    expect(latest(sockets).sent).toEqual([`{"type":"set_wake_word","on":${on}}`]);
    expect(link.wakeWord).toEqual(known('failed', true));
  });

  test.each(['on', 'off', 'failed'])('the wait ends with the next status, also when it is %s as before', (name) => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(status(name));
    link.setWakeWord(true);
    // However long it takes, and whatever else comes.
    vi.advanceTimersByTime(60_000);
    latest(sockets).receive(SHOW_STATS);
    latest(sockets).receive('{"type":"state","state":"thinking"}');
    expect(link.wakeWord).toEqual(known(name, true));
    latest(sockets).receive(status(name));
    expect(link.wakeWord).toEqual(known(name));
  });

  test('asking again while it waits sends it again, so a message that was lost does not hold it', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(status('on'));
    link.setWakeWord(false);
    link.setWakeWord(false);
    expect(latest(sockets).sent).toEqual(['{"type":"set_wake_word","on":false}', '{"type":"set_wake_word","on":false}']);
  });

  test('without a status, connecting or away, asking sends nothing', () => {
    const { link, sockets } = connectedLink();
    expect(link.setWakeWord(true)).toBe(false);
    latest(sockets).receive(status('on'));
    latest(sockets).fail();
    expect(link.setWakeWord(false)).toBe(false);
    vi.advanceTimersByTime(RECONNECT_DELAY);
    expect(link.status).toBe('connecting');
    expect(link.setWakeWord(false)).toBe(false);
    expect(sockets.flatMap((socket) => socket.sent)).toEqual([]);
  });

  test('a lost connection ends the wait and leaves no status, through every try, until Jarvis says it again', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(status('on'));
    link.setWakeWord(false);
    latest(sockets).fail();
    expect(link.wakeWord).toEqual({ kind: 'away' });
    vi.advanceTimersByTime(RECONNECT_DELAY);
    latest(sockets).fail();
    expect(link.wakeWord).toEqual({ kind: 'away' });
    vi.advanceTimersByTime(RECONNECT_DELAY);
    latest(sockets).open();
    // He may have come back without the setting.
    expect(link.wakeWord).toBeNull();
    latest(sockets).receive(status('off'));
    expect(link.wakeWord).toEqual(known('off'));
  });

  test('a Jarvis that never spoke of it is not missed when he is away', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).fail();
    expect(link.wakeWord).toBeNull();
  });

  test('only a change notifies its subscribers, once, and never those of the Panel or the timers', () => {
    const { link, sockets } = connectedLink();
    let calls = 0;
    let others = 0;
    const unsubscribe = link.subscribeWakeWord(() => (calls += 1));
    latest(sockets).receive(status('on'));
    link.subscribePanel(() => (others += 1));
    link.subscribeTimers(() => (others += 1));
    latest(sockets).receive(status('on'));
    expect(calls).toBe(1);
    link.setWakeWord(true);
    link.setWakeWord(true);
    expect(calls).toBe(2);
    latest(sockets).receive(status('on'));
    expect([calls, others]).toEqual([3, 0]);
    latest(sockets).receive('{"type":"state","state":"thinking"}');
    latest(sockets).receive(SHOW_STATS);
    expect(calls).toBe(3);
    unsubscribe();
    latest(sockets).receive(status('off'));
    expect(calls).toBe(3);
  });
});

describe('the board', () => {
  const RENAME = { id: 'timers/11', area: 'Timers 11', title: 'Rename a timer', checks: [{ number: 3, text: 'It shows', met: false }], met: 0, total: 1 };
  const none = { total: 0, cards: [] };
  const board = (place: string, card: object = RENAME) =>
    JSON.stringify({ type: 'show_board', as_of: 'Files of today', todo: none, doing: none, waiting: none, done: none, bin: none, [place]: { total: 1, cards: [card] } });
  const REFUSED = '{"type":"board_refused","card":"timers/11","reason":"No."}';

  function withBoard() {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(board('todo'));
    let changes = 0;
    link.subscribePanel(() => {
      changes += 1;
    });
    /** Where the card shows. */
    const where = () => {
      const view = link.boardView;
      const shown = view === null ? null : shownBoard(view);
      return shown === null ? null : (['todo', 'doing', 'waiting', 'done', 'bin'] as const).filter((place) => shown[place].cards.length === 1);
    };
    return { link, socket, where, changes: () => changes };
  }

  test('a move is sent once and shows at once; the board that answers it leaves nothing to wait for', () => {
    const { link, socket, where, changes } = withBoard();
    expect(link.moveCard('timers/11', 'doing')).toBe(true);
    expect([socket.sent, where(), changes(), vi.getTimerCount()]).toEqual([['{"type":"move_card","card":"timers/11","to":"doing"}'], ['doing'], 1, 1]);
    socket.receive(board('doing'));
    expect([where(), vi.getTimerCount()]).toEqual([['doing'], 0]);
  });

  test('a tick is sent with the number of the check in its file, and shows at once', () => {
    const { link, socket } = withBoard();
    expect(link.tickCheck('timers/11', { number: 3, text: 'It shows', met: false }, true)).toBe(true);
    expect([socket.sent, link.boardView && shownBoard(link.boardView).todo.cards[0]?.met]).toEqual([
      ['{"type":"tick_check","card":"timers/11","number":3,"met":true}'],
      1,
    ]);
  });

  test('a move to where the card is, of a card that is not there, or without a board sends nothing', () => {
    const { link, socket } = withBoard();
    expect([link.moveCard('timers/11', 'todo'), link.moveCard('timers/12', 'doing')]).toEqual([false, false]);
    socket.receive(HIDE_PANEL);
    expect([link.moveCard('timers/11', 'doing'), link.tickCheck('timers/11', { number: 3, text: '', met: false }, true), socket.sent]).toEqual([false, false, []]);
  });

  test('without an answer the card is back after 3 s, and the reason goes 6 s later', () => {
    const { link, where } = withBoard();
    link.moveCard('timers/11', 'doing');
    vi.advanceTimersByTime(2999);
    expect(where()).toEqual(['doing']);
    vi.advanceTimersByTime(1);
    expect([where(), link.boardView?.refusal?.reason]).toEqual([['todo'], null]);
    vi.advanceTimersByTime(5999);
    expect(link.boardView?.refusal).not.toBeNull();
    vi.advanceTimersByTime(1);
    expect([link.boardView?.refusal, vi.getTimerCount()]).toEqual([null, 0]);
  });

  test('a refusal takes the move back; without a board it is nothing and opens nothing', () => {
    const { link, socket, where } = withBoard();
    link.moveCard('timers/11', 'done');
    socket.receive(REFUSED);
    expect([where(), link.boardView?.refusal?.reason]).toEqual([['todo'], 'No.']);
    link.closePanel();
    socket.receive(REFUSED);
    expect([link.shownPanel, vi.getTimerCount()]).toEqual([null, 0]);
  });

  test.each<[string, (parts: ReturnType<typeof withBoard>) => void]>([
    ['closed', ({ link }) => link.closePanel()],
    ['replaced', ({ socket }) => socket.receive(SHOW_STATS)],
    ['left behind by a stop', ({ link }) => link.stop()],
  ])('a board that is %s forgets what waited: no timer is left, and the next one starts anew', (_, leave) => {
    const parts = withBoard();
    parts.link.moveCard('timers/11', 'bin');
    leave(parts);
    expect([parts.link.boardView, vi.getTimerCount()]).toEqual([null, 0]);
  });

  test('an update does not end the wait for another Panel the menu asked for, a refusal neither; the Panel does', () => {
    const { link, socket } = withBoard();
    link.openPanel('calendar');
    socket.receive(board('doing'));
    socket.receive(REFUSED);
    expect(link.openingPanel).toBe('calendar');
    link.openPanel('board');
    socket.receive(board('doing'));
    expect(link.openingPanel).toBeNull();
  });
});

describe('the memory', () => {
  const fact = (id: number) => ({ id, text: `Fact ${id}`, origin: 'noted', day: 'Today' });
  const memory = (ids: readonly number[], removed?: number) =>
    JSON.stringify({ type: 'show_memory', facts: ids.map(fact), ...(removed === undefined ? {} : { removed: { id: removed, text: `Fact ${removed}` } }) });
  const REFUSED = '{"type":"memory_refused","reason":"No."}';

  function withMemory(...list: Parameters<typeof memory>) {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(memory(...list));
    let changes = 0;
    link.subscribePanel(() => {
      changes += 1;
    });
    return { link, socket, changes: () => changes, ids: () => link.memoryView?.sent.facts.map(({ id }) => id) };
  }

  test('a delete is sent once however often it is tapped, and the list with the answer leaves nothing to wait for', () => {
    const { link, socket, changes, ids } = withMemory([2, 1]);
    expect([link.shownPanel, link.forgetFact(2), link.forgetFact(2)]).toEqual(['memory', true, false]);
    expect([socket.sent, ids(), changes(), vi.getTimerCount()]).toEqual([['{"type":"forget_fact","id":2}'], [2, 1], 1, 1]);
    socket.receive(memory([1], 2));
    expect([ids(), link.memoryView?.waiting, vi.getTimerCount()]).toEqual([[1], [], 0]);
  });

  test('Undo is sent once too', () => {
    const { link, socket } = withMemory([1], 2);
    expect([link.restoreFact(2), link.restoreFact(2), socket.sent]).toEqual([true, false, ['{"type":"restore_fact","id":2}']]);
  });

  test('a fact that is not there, or none on the screen, sends nothing', () => {
    const { link, socket } = withMemory([1], 2);
    expect([link.forgetFact(2), link.restoreFact(1)]).toEqual([false, false]);
    socket.receive(SHOW_STATS);
    expect([link.memoryView, link.forgetFact(1), link.restoreFact(2), socket.sent]).toEqual([null, false, false, []]);
  });

  test('without an answer the fact is whole again after 3 s, and that is said for 6 s', () => {
    const { link } = withMemory([2, 1]);
    link.forgetFact(2);
    vi.advanceTimersByTime(2999);
    expect(link.memoryView?.waiting).toHaveLength(1);
    vi.advanceTimersByTime(1);
    expect([link.memoryView?.waiting, link.memoryView?.refusal?.reason]).toEqual([[], null]);
    vi.advanceTimersByTime(6000);
    expect([link.memoryView?.refusal, vi.getTimerCount()]).toEqual([null, 0]);
  });

  test('a refusal says why; without the list it is nothing and opens nothing', () => {
    const { link, socket, ids } = withMemory([2, 1]);
    link.forgetFact(2);
    socket.receive(REFUSED);
    expect([ids(), link.memoryView?.waiting, link.memoryView?.refusal?.reason]).toEqual([[2, 1], [], 'No.']);
    link.closePanel();
    socket.receive(REFUSED);
    expect([link.shownPanel, vi.getTimerCount()]).toEqual([null, 0]);
  });

  test('when the connection drops nothing waits any more', () => {
    const { link, socket } = withMemory([2, 1]);
    link.forgetFact(2);
    socket.fail();
    expect(link.memoryView).toBeNull();
  });

  test('a fact noted meanwhile does not end the wait for another Panel the menu asked for; its own Panel does', () => {
    const { link, socket } = withMemory([1]);
    link.openPanel('calendar');
    socket.receive(memory([2, 1]));
    socket.receive(REFUSED);
    expect(link.openingPanel).toBe('calendar');
    link.openPanel('memory');
    socket.receive(memory([2, 1]));
    expect(link.openingPanel).toBeNull();
  });
});

describe('a search', () => {
  test('shows until it is closed, another replaces it, and it is gone with the connection', () => {
    const search = (id: number) => JSON.stringify({ type: 'show_search', id, results: [{ title: 'a', site: 'b', text: '', picture: false }] });
    const { create, sockets } = socketFactory();
    const link = new JarvisLink({ createSocket: create });
    link.start();
    const socket = latest(sockets);
    socket.open();
    socket.receive(search(1));
    expect([link.shownPanel, link.searchPanel?.id]).toEqual(['search', 1]);
    socket.receive(search(2));
    expect([link.shownPanel, link.searchPanel?.id]).toEqual(['search', 2]);
    socket.receive(HIDE_PANEL);
    expect([link.shownPanel, link.searchPanel]).toEqual([null, null]);
    socket.receive(search(3));
    socket.fail();
    expect([link.shownPanel, link.searchPanel]).toEqual([null, null]);
  });
});

describe('the alerts', () => {
  const alerts = (...texts: readonly string[]) =>
    JSON.stringify({ type: 'show_alerts', alerts: texts.map((text) => ({ kind: 'notice', text, day: 'Today', time: '1:30 PM', new: true })), has_more: false });
  const unseen = (count: number) => JSON.stringify({ type: 'alerts_unseen', count });

  function withAlerts() {
    const { link, sockets } = connectedLink();
    let changes = 0;
    link.subscribePanel(() => {
      changes += 1;
    });
    return { link, socket: latest(sockets), changes: () => changes, texts: () => link.alertsPanel?.alerts.map(({ text }) => text) };
  }

  test('open with what Jarvis told, another list replaces it, and closing sends PanelClosed', () => {
    const { link, socket, texts } = withAlerts();
    socket.receive(alerts('a'));
    expect([link.shownPanel, texts()]).toEqual(['alerts', ['a']]);
    socket.receive(alerts('b', 'a'));
    expect(texts()).toEqual(['b', 'a']);
    link.closePanel();
    expect([link.shownPanel, link.alertsPanel, socket.sent]).toEqual([null, null, ['{"type":"panel_closed"}']]);
  });

  test('how many are not seen is what Jarvis said last, with and without a Panel, and is told only when it changes', () => {
    const { link, socket, changes } = withAlerts();
    expect(link.unseenAlerts).toBe(0);
    socket.receive(unseen(2));
    socket.receive(unseen(2));
    expect([link.unseenAlerts, link.shownPanel, changes()]).toEqual([2, null, 1]);
    socket.receive(alerts('a'));
    expect(link.unseenAlerts).toBe(2);
    socket.receive(unseen(0));
    expect([link.unseenAlerts, link.shownPanel, changes()]).toEqual([0, 'alerts', 3]);
  });

  test('when the connection drops the number is gone by the time that is told', () => {
    const { link, socket } = withAlerts();
    socket.receive(unseen(2));
    const told: number[] = [];
    link.subscribePanel(() => told.push(link.unseenAlerts));
    socket.fail();
    expect(told).toEqual([0]);
  });

  test('neither a number nor an alert that arrives ends the wait for another Panel the menu asked for; its own Panel does', () => {
    const { link, socket } = withAlerts();
    socket.receive(alerts('a'));
    link.openPanel('calendar');
    socket.receive(unseen(1));
    socket.receive(alerts('b', 'a'));
    expect(link.openingPanel).toBe('calendar');
    link.openPanel('alerts');
    socket.receive(unseen(0));
    expect(link.openingPanel).toBe('alerts');
    socket.receive(alerts('b', 'a'));
    expect(link.openingPanel).toBeNull();
  });
});

describe('whether the internet is gone', () => {
  const internet = (gone: boolean) => JSON.stringify({ type: 'internet', gone });

  test('is what Jarvis said last, and is told only when it changes', () => {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    const told: boolean[] = [];
    link.subscribePanel(() => told.push(link.isInternetGone));
    expect(link.isInternetGone).toBe(false);
    for (const gone of [false, true, true, false]) {
      socket.receive(internet(gone));
      expect(link.isInternetGone).toBe(gone);
    }
    expect(told).toEqual([true, false]);
  });

  test('when the connection drops it is forgotten by the time that is told, until Jarvis says it again', () => {
    const { link, sockets } = connectedLink();
    latest(sockets).receive(internet(true));
    const told: boolean[] = [];
    link.subscribePanel(() => told.push(link.isInternetGone));
    latest(sockets).fail();
    expect(told).toEqual([false]);
    vi.advanceTimersByTime(RECONNECT_DELAY);
    latest(sockets).open();
    expect(link.isInternetGone).toBe(false);
    latest(sockets).receive(internet(true));
    expect(link.isInternetGone).toBe(true);
  });
});

describe('the conversations', () => {
  const list = (...ids: readonly number[]) =>
    JSON.stringify({ type: 'show_conversations', conversations: ids.map((id) => ({ id, title: 'hello', day: 'Today', time: '1:30 PM', present: false })), total: ids.length });
  const OPENED = '{"type":"show_conversation","id":1,"exchanges":[{"asked":"hello"}],"has_more":false}';
  const REFUSED = '{"type":"conversation_refused","id":1,"reason":"Gone."}';
  const ASK = '{"type":"open_conversation","id":1}';

  function withConversations() {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(list(2, 1));
    /** The one that is waited for, the one that is open, and why one did not open. */
    const now = () => [link.conversationsView?.asked?.id ?? null, link.conversationsView?.opened?.id ?? null, link.conversationsView?.refusal ?? null];
    return { link, socket, now };
  }

  test('a tapped one is asked for once, opens, and going back tells Jarvis nothing', () => {
    const { link, socket, now } = withConversations();
    expect([link.shownPanel, link.openConversation(1), link.openConversation(1), now()]).toEqual(['conversations', true, false, [1, null, null]]);
    socket.receive(OPENED);
    expect([now(), vi.getTimerCount()]).toEqual([[null, 1, null], 0]);
    link.closeConversation();
    expect([now(), link.shownPanel, socket.sent]).toEqual([[null, null, null], 'conversations', [ASK]]);
  });

  test('one that is gone, and an answer that never comes, leave the list and are told for a while', () => {
    const { link, socket, now } = withConversations();
    link.openConversation(1);
    socket.receive(REFUSED);
    expect(now()).toEqual([null, null, expect.objectContaining({ reason: 'Gone.' })]);
    vi.advanceTimersByTime(REFUSAL_TIME);
    expect(now()).toEqual([null, null, null]);
    link.openConversation(1);
    vi.advanceTimersByTime(ANSWER_WAIT);
    expect(now()).toEqual([null, null, expect.objectContaining({ reason: null })]);
  });

  test('nothing opens after the page was closed, and nothing is asked for without it', () => {
    const { link, socket } = withConversations();
    link.openConversation(1);
    link.closePanel();
    socket.receive(OPENED);
    expect([link.shownPanel, link.conversationsView, link.openConversation(1), vi.getTimerCount()]).toEqual([null, null, false, 0]);
  });

  test('the menu and a tap on a conversation each end the wait for the other, as Jarvis drops it', () => {
    const { link, socket, now } = withConversations();
    link.openConversation(1);
    link.openPanel('board');
    expect([now(), link.openingPanel]).toEqual([[null, null, null], 'board']);
    link.openConversation(1);
    expect([now(), link.openingPanel]).toEqual([[1, null, null], null]);
    expect(socket.sent).toEqual([ASK, '{"type":"open_panel","panel":"board"}', ASK]);
  });

  const AFTER = '{"type":"show_conversations","conversations":[{"id":2,"title":"hello","day":"Today","time":"1:30 PM","present":false}],"total":1,"removed":{"kind":"one","id":1,"title":"hello"}}';

  test('Continue, the bin and Undo each send one message, and only for what is there', () => {
    const { link, socket } = withConversations();
    expect([link.continueConversation(1), link.deleteConversation(1), link.restoreConversation(1)]).toEqual([false, false, false]);
    link.openConversation(1);
    socket.receive(OPENED);
    expect([link.continueConversation(1), link.continueConversation(1), link.deleteConversation(1)]).toEqual([true, false, false]);
    socket.receive(REFUSED);
    expect([link.deleteConversation(1), link.conversationsView?.opened]).toEqual([true, null]);
    socket.receive(AFTER);
    expect(link.restoreConversation(1)).toBe(true);
    socket.receive(list(2, 1));
    expect([link.conversationsView?.wish, link.conversationsView?.list.removed, vi.getTimerCount()]).toEqual([null, null, 0]);
    expect(socket.sent.slice(1)).toEqual(['continue', 'delete', 'restore'].map((kind) => `{"type":"${kind}_conversation","id":1}`));
    link.closePanel();
    expect(link.continueConversation(1)).toBe(false);
  });

  test('Delete all and its Undo each send one message, only for what is there, and a refusal without an id is theirs', () => {
    const { link, socket } = withConversations();
    const refusal = () => link.conversationsView?.refusal?.reason;
    expect([link.restoreAllConversations(), link.deleteAllConversations(), link.deleteAllConversations()]).toEqual([false, true, false]);
    socket.receive('{"type":"conversation_refused","reason":"Not now."}');
    expect([link.conversationsView?.wish, refusal(), link.deleteAllConversations()]).toEqual([null, 'Not now.', true]);
    socket.receive('{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"all","count":118}}');
    expect([link.conversationsView?.wish, refusal(), link.deleteAllConversations(), link.restoreAllConversations()]).toEqual([null, undefined, false, true]);
    socket.receive(list(2, 1));
    expect([link.conversationsView?.wish, link.conversationsView?.list.total, vi.getTimerCount()]).toEqual([null, 2, 0]);
    expect(socket.sent).toEqual(['delete', 'delete', 'restore'].map((kind) => `{"type":"${kind}_all_conversations"}`));
    link.closePanel();
    expect(link.deleteAllConversations()).toBe(false);
  });

  test('a list after a change keeps the wait of the menu and the opening, and the one the menu asked for starts anew', () => {
    const { link, socket } = withConversations();
    const opening = link.conversationsView?.opening;
    link.openPanel('board');
    socket.receive(AFTER);
    expect([link.openingPanel, link.conversationsView?.opening === opening]).toEqual(['board', true]);
    link.openPanel('conversations');
    socket.receive(list(2));
    expect([link.openingPanel, link.conversationsView?.opening === opening]).toEqual([null, false]);
  });
});

describe('the calendar of whole months', () => {
  const SHOW_RING = '{"type":"show_calendar","view":"ring","title":"This week","days":[{"label":"Today","events":[]}],"has_more":false}';
  const REFUSED = '{"type":"month_refused","month":"2027-01","reason":"No."}';
  const OPEN = (month: string) => `{"type":"open_month","month":"${month}"}`;

  function withMonth() {
    const { link, sockets } = connectedLink();
    const socket = latest(sockets);
    socket.receive(monthLine(DECEMBER));
    /** The Panel, the month that shows in it, and the one that is waited for. */
    const now = () => [link.shownPanel, link.monthView?.shown.month ?? null, link.monthView?.turn?.month ?? null];
    return { link, socket, now };
  }

  /** A calendar that opened with an event of this name in its month. */
  function connectedLinkWith(title: string) {
    const parts = connectedLink();
    const socket = latest(parts.sockets);
    const [first, ...rest] = DECEMBER.days;
    if (first === undefined) {
      throw new Error('December has no days');
    }
    const events = [{ time: 'All day', title, place: null, next: false }];
    socket.receive(monthLine({ ...DECEMBER, days: [{ ...first, total: 1, events }, ...rest] }));
    return { link: parts.link, socket };
  }

  test('a month opens the calendar, which has no other events then', () => {
    const { link, now } = withMonth();
    expect([now(), link.calendarPanel, vi.getTimerCount()]).toEqual([['calendar', '2026-12', null], null, 0]);
  });

  test('the ring takes its place, and a month that of the ring', () => {
    const { link, socket, now } = withMonth();
    socket.receive(SHOW_RING);
    expect([now(), link.calendarPanel?.view]).toEqual([['calendar', null, null], 'ring']);
    socket.receive(monthLine(DECEMBER));
    expect([now(), link.calendarPanel]).toEqual([['calendar', '2026-12', null], null]);
  });

  test('a turn sends the name Jarvis gave, once, and its month leaves nothing to wait for', () => {
    const { link, socket, now } = withMonth();
    expect(link.turnMonth('next')).toBe(true);
    expect([socket.sent, now(), vi.getTimerCount()]).toEqual([[OPEN('2027-01')], ['calendar', '2026-12', '2027-01'], 1]);
    socket.receive(monthLine(JANUARY));
    expect([socket.sent.length, now(), vi.getTimerCount()]).toEqual([1, ['calendar', '2027-01', null], 0]);
  });

  test('two quick turns the same way end on the last one, asked for when Jarvis has named it', () => {
    const { link, socket, now } = withMonth();
    link.turnMonth('next');
    link.turnMonth('next');
    expect(socket.sent).toEqual([OPEN('2027-01')]);
    socket.receive(monthLine(JANUARY));
    expect(socket.sent).toEqual([OPEN('2027-01'), OPEN('2027-02')]);
    socket.receive(monthLine(FEBRUARY));
    expect([now(), vi.getTimerCount()]).toEqual([['calendar', '2027-02', null], 0]);
  });

  test('there and back: only the last answer counts', () => {
    const { link, socket, now } = withMonth();
    link.turnMonth('next');
    link.turnMonth('previous');
    socket.receive(monthLine(JANUARY));
    expect([socket.sent, now()]).toEqual([[OPEN('2027-01'), OPEN('2026-12')], ['calendar', '2026-12', '2026-12']]);
    socket.receive(monthLine(DECEMBER));
    expect(now()).toEqual(['calendar', '2026-12', null]);
  });

  test('nothing is sent at the end of what can be opened, or without a month', () => {
    const { link, socket } = withMonth();
    socket.receive(monthLine({ ...DECEMBER, next: null }));
    expect(link.turnMonth('next')).toBe(false);
    socket.receive(SHOW_RING);
    expect([link.turnMonth('previous'), socket.sent]).toEqual([false, []]);
  });

  test('without an answer the shown month is back after 13 s, and the reason goes 6 s later', () => {
    const { link, now } = withMonth();
    link.turnMonth('next');
    vi.advanceTimersByTime(12_999);
    expect(now()).toEqual(['calendar', '2026-12', '2027-01']);
    vi.advanceTimersByTime(1);
    expect([now(), link.monthView?.refusal?.reason]).toEqual([['calendar', '2026-12', null], null]);
    vi.advanceTimersByTime(6000);
    expect([link.monthView?.refusal, vi.getTimerCount()]).toEqual([null, 0]);
  });

  test('a refusal brings the shown month back with its reason; without a month it opens nothing', () => {
    const { link, socket, now } = withMonth();
    link.turnMonth('next');
    socket.receive(REFUSED);
    expect([now(), link.monthView?.refusal?.reason]).toEqual([['calendar', '2026-12', null], 'No.']);
    link.closePanel();
    socket.receive(REFUSED);
    expect([link.shownPanel, vi.getTimerCount()]).toEqual([null, 0]);
  });

  describe('a turn whose month comes after the calendar was left', () => {
    test.each<[string, (parts: ReturnType<typeof withMonth>) => void, string | null]>([
      ['by the screen', ({ link }) => link.closePanel(), null],
      ['by Jarvis', ({ socket }) => socket.receive(HIDE_PANEL), null],
      ['for the stats', ({ socket }) => socket.receive(SHOW_STATS), 'stats'],
    ])('%s does not open it again', (_, leave, shown) => {
      const parts = withMonth();
      parts.link.turnMonth('next');
      leave(parts);
      parts.socket.receive(monthLine(JANUARY));
      expect([parts.link.shownPanel, parts.link.monthView, vi.getTimerCount()]).toEqual([shown, null, 0]);
    });

    test('is not taken for the one the menu asked for, which opens it', () => {
      const { link, socket, now } = withMonth();
      link.turnMonth('next');
      link.closePanel();
      link.openPanel('calendar');
      socket.receive(monthLine(JANUARY));
      expect([link.shownPanel, link.openingPanel]).toEqual([null, 'calendar']);
      socket.receive(monthLine(DECEMBER));
      expect([now(), link.openingPanel]).toEqual([['calendar', '2026-12', null], null]);
    });

    test('the menu gets this month also when a turn asked for that one too', () => {
      const { link, socket, now } = withMonth();
      link.turnMonth('next');
      link.turnMonth('previous');
      link.closePanel();
      link.openPanel('calendar');
      socket.receive(monthLine(DECEMBER));
      expect([now(), link.openingPanel]).toEqual([['calendar', '2026-12', null], null]);
    });
  });

  test('the menu opens this month anew over another one, which stays until then', () => {
    const { link, socket, now } = withMonth();
    const first = link.monthView?.opening;
    link.turnMonth('next');
    socket.receive(monthLine(JANUARY));
    expect(link.monthView?.opening).toBe(first);
    link.openPanel('calendar');
    expect(now()).toEqual(['calendar', '2027-01', null]);
    socket.receive(monthLine(DECEMBER));
    expect([now(), link.openingPanel]).toEqual([['calendar', '2026-12', null], null]);
    expect(link.monthView?.opening).not.toBe(first);
  });

  test('a month that is left is forgotten, also the one it opened with', () => {
    const { link, socket } = connectedLinkWith('Dentist');
    link.turnMonth('next');
    expect(JSON.stringify(link.monthView)).toContain('Dentist');
    socket.receive(monthLine(JANUARY));
    expect(JSON.stringify(link.monthView)).not.toContain('Dentist');
  });

  test('the month the menu asked for opens also when Jarvis closed the old Panel first', () => {
    const { link, socket, now } = withMonth();
    link.turnMonth('next');
    link.turnMonth('previous');
    link.openPanel('calendar');
    socket.receive(HIDE_PANEL);
    socket.receive(monthLine(DECEMBER));
    expect(now()).toEqual(['calendar', '2026-12', null]);
  });

  test('a button for another Panel drops the turn, whose answer then ends no wait', () => {
    const { link, socket, now } = withMonth();
    link.turnMonth('next');
    link.openPanel('calendar_week');
    expect(now()).toEqual(['calendar', '2026-12', null]);
    socket.receive(monthLine(JANUARY));
    expect([now(), link.openingPanel]).toEqual([['calendar', '2026-12', null], 'calendar_week']);
    socket.receive(SHOW_RING);
    expect([link.calendarPanel?.view, link.openingPanel, vi.getTimerCount()]).toEqual(['ring', null, 0]);
  });

  test('a turn drops the Panel that was asked for before it', () => {
    const { link } = withMonth();
    link.openPanel('calendar_week');
    link.turnMonth('next');
    expect([link.openingPanel, vi.getTimerCount()]).toEqual([null, 1]);
  });

  test('a lost connection forgets the month and its turn', () => {
    const { link, socket } = withMonth();
    link.turnMonth('next');
    socket.fail();
    expect([link.shownPanel, link.monthView, link.turnMonth('next')]).toEqual([null, null, false]);
  });
});
