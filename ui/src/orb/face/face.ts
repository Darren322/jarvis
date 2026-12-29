/**
 * The Orb's face as numbers: springs move it from pose to pose, it blinks and
 * glances around, and `frame` is what a renderer draws. No browser and no GL.
 */

import { levelResponse } from '../look';
import { chaseAngle, danceStep, type Pose, type PoseName, POSES, REST } from './poses';
import { Spring } from './spring';

const PARTS = Object.keys(REST) as (keyof Pose)[];

/** How fast each part moves and how much it bounces. The others use the first row. */
const DEFAULT_MOTION = [15, 0.68] as const;
const MOTION: Partial<Record<keyof Pose, readonly [speed: number, damping: number]>> = {
  eyeHeight: [26, 0.62], lid: [24, 0.85], lidRight: [24, 0.85], cheek: [22, 0.8], shut: [30, 0.9], bend: [20, 0.85],
  mouthOpen: [26, 0.7], roll: [11, 0.5], squash: [17, 0.36], size: [13, 0.42], x: [12, 0.5], y: [12, 0.5], light: [9, 1], dizzy: [9, 1], follow: [9, 1],
  presence: [16, 1],
};
const GAZE_SPEED = 19;
const GAZE_DAMPING = 0.8;

const BLINK_SECONDS = 0.17;
const BLINK_WAIT = [2.2, 6] as const;
/** How long it keeps looking at a touch that ended, in seconds. */
const WATCH_SECONDS = 1.6;
/** Poses whose eyes are already closed, or too busy to blink. */
const NO_BLINK: ReadonlySet<PoseName> = new Set(['asleep', 'giggle', 'pleased', 'purr', 'dizzy', 'wince', 'sneeze', 'gulp', 'dance', 'hidden']);
/** How far the voice opens the mouth. */
const VOICE_OPENING = 0.17;

/** What one frame of the face needs; reused, so copy what you keep. Lengths in ring radii. */
export interface FaceFrame {
  /** Per eye: x, y, half width, half height. */
  readonly eyes: Float32Array;
  /** Per eye: top lid, slant, cheek, bend. */
  readonly lids: Float32Array;
  /** x, y, half width, curve. */
  readonly mouth: Float32Array;
  mouthOpen: number;
  roll: number;
  scaleX: number;
  scaleY: number;
  x: number;
  y: number;
  light: number;
  dizzy: number;
  /** 0 when the face is gone, 1 when it is there. */
  presence: number;
}

function clamp(value: number, low = 0, high = 1): number {
  return Math.min(high, Math.max(low, value));
}

export class Face {
  readonly frame: FaceFrame = {
    eyes: new Float32Array(8), lids: new Float32Array(8), mouth: new Float32Array(4),
    mouthOpen: 0, roll: 0, scaleX: 1, scaleY: 1, x: 0, y: 0, light: 1, dizzy: 0, presence: 1,
  };
  readonly #springs: Record<keyof Pose, Spring>;
  readonly #gazeX = new Spring(0, GAZE_SPEED, GAZE_DAMPING);
  readonly #gazeY = new Spring(0, GAZE_SPEED, GAZE_DAMPING);
  readonly #random: () => number;
  readonly #isStill: boolean;
  #pose: PoseName = 'idle';
  #poseSeconds = 0;
  #blink = 1;
  #blinkIn: number = BLINK_WAIT[0];
  #glanceX = 0;
  #glanceY = 0;
  #glanceIn = 3;
  #watchX = 0;
  #watchY = 0;
  #watching = 0;
  /** Whether a finger is down: it then looks there until the finger lifts. */
  isTouched = false;

  /** `isStill` (reduced motion) goes from pose to pose at once and never blinks or glances. */
  constructor(random: () => number = Math.random, isStill = false) {
    this.#random = random;
    this.#isStill = isStill;
    this.#springs = Object.fromEntries(
      PARTS.map((part) => [part, new Spring(REST[part], ...(MOTION[part] ?? DEFAULT_MOTION))]),
    ) as Record<keyof Pose, Spring>;
  }

  /** How long it has had this pose, in seconds. */
  get poseSeconds(): number {
    return this.#poseSeconds;
  }

  /** Looks towards a touch: a direction from the middle of the Orb, in ring radii. */
  watch(x: number, y: number): void {
    const distance = Math.hypot(x, y) || 1;
    const reach = 1 - Math.exp(-distance / 1.6);
    this.#watchX = (x / distance) * reach;
    this.#watchY = (y / distance) * reach;
    this.#watching = WATCH_SECONDS;
  }

  step(dt: number, pose: PoseName, level: number): FaceFrame {
    if (pose !== this.#pose) {
      this.#enter(pose);
    }
    this.#poseSeconds += dt;
    this.#stepLife(dt);
    const springs = this.#springs;
    if (pose === 'dance' && !this.#isStill) {
      const { x, y, roll } = danceStep(this.#poseSeconds);
      springs.x.target = x;
      springs.y.target = y;
      springs.roll.target = roll;
    }
    const follow = springs.follow.value;
    if (pose === 'chase') {
      const angle = chaseAngle(this.#poseSeconds);
      this.#gazeX.target = Math.cos(angle);
      this.#gazeY.target = Math.sin(angle);
    } else {
      const awayX = this.#watching > 0 ? this.#watchX : this.#glanceX;
      const awayY = this.#watching > 0 ? this.#watchY : this.#glanceY;
      this.#gazeX.target = clamp(springs.gazeX.value + awayX * follow, -1, 1);
      this.#gazeY.target = clamp(springs.gazeY.value + awayY * follow, -1, 1);
    }
    for (const part of PARTS) {
      this.#move(springs[part], dt);
    }
    this.#move(this.#gazeX, dt);
    this.#move(this.#gazeY, dt);
    this.#fill(level);
    return this.frame;
  }

  #move(spring: Spring, dt: number): void {
    if (this.#isStill) {
      spring.snap();
    } else {
      spring.step(dt);
    }
  }

  #enter(pose: PoseName): void {
    this.#pose = pose;
    this.#poseSeconds = 0;
    for (const part of PARTS) {
      this.#springs[part].target = POSES[pose][part] ?? REST[part];
    }
    // A push at the moment of change; the springs carry it out.
    const { squash, size, roll, y } = this.#springs;
    switch (pose) {
      case 'giggle':
      case 'pleased':
      case 'woken':
        squash.velocity += 6;
        y.velocity -= 4;
        break;
      case 'alarm':
        squash.velocity += 8;
        y.velocity -= 6;
        break;
      case 'wince':
        squash.velocity -= 6;
        break;
      case 'gulp':
        squash.velocity -= 8;
        size.velocity += 2.6;
        break;
      case 'dizzy':
        roll.velocity += 9;
        break;
      case 'listening':
        size.velocity += 1.6;
        break;
      default:
    }
  }

  #between([least, most]: readonly [number, number]): number {
    return least + (most - least) * this.#random();
  }

  /** Blinks and small glances: what makes it look alive while nothing happens. */
  #stepLife(dt: number): void {
    if (!this.isTouched) {
      this.#watching = Math.max(0, this.#watching - dt);
    }
    if (this.#isStill) {
      return;
    }
    if (this.#blink < 1) {
      this.#blink = Math.min(1, this.#blink + dt / BLINK_SECONDS);
    } else if ((this.#blinkIn -= dt) <= 0) {
      this.#blinkIn = this.#between(BLINK_WAIT);
      this.#blink = NO_BLINK.has(this.#pose) ? 1 : 0;
    }
    if ((this.#glanceIn -= dt) <= 0) {
      const isAway = this.#glanceX !== 0 || this.#glanceY !== 0;
      this.#glanceX = isAway ? 0 : this.#between([-0.6, 0.6]);
      this.#glanceY = isAway ? 0 : this.#between([-0.35, 0.35]);
      this.#glanceIn = isAway ? this.#between([1.5, 5]) : this.#between([0.5, 1.6]);
    }
  }

  /** The face sits on a ball: it slides with the gaze, and the far eye gets narrower. */
  #fill(level: number): void {
    const springs = this.#springs;
    const { eyes, lids, mouth } = this.frame;
    const gazeX = this.#gazeX.value;
    const gazeY = this.#gazeY.value;
    const blink = this.#blink < 1 ? Math.sin(Math.PI * this.#blink) ** 0.6 : 0;
    for (let eye = 0; eye < 2; eye += 1) {
      const isRight = eye === 1;
      const side = isRight ? 1 : -1;
      const scale = (isRight ? springs.right : springs.left).value;
      const along = clamp(side * springs.eyeGap.value + gazeX * 0.32, -0.95, 0.95);
      const wink = isRight ? springs.shut.value : 0;
      const shut = clamp(Math.max(blink, wink));
      const open = 1 - shut * 0.93;
      const at = eye * 4;
      eyes[at] = along * 0.98;
      eyes[at + 1] = springs.eyeY.value + gazeY * 0.3 + (1 - open) * 0.05;
      eyes[at + 2] = Math.max(0.02, springs.eyeWidth.value * scale * Math.sqrt(1 - along * along * 0.8) * (1 + shut * 0.15));
      eyes[at + 3] = Math.max(0.022, springs.eyeHeight.value * scale * open);
      lids[at] = clamp(springs.lid.value + (isRight ? springs.lidRight.value : 0));
      lids[at + 1] = -side * springs.slant.value;
      lids[at + 2] = clamp(springs.cheek.value * (1 - wink));
      lids[at + 3] = springs.bend.value - wink * 0.3;
    }
    const voice = this.#pose === 'speaking' ? levelResponse(level) * VOICE_OPENING : 0;
    const open = Math.max(0, springs.mouthOpen.value + voice);
    mouth[0] = springs.mouthX.value + gazeX * 0.4;
    mouth[1] = springs.mouthY.value + gazeY * 0.24;
    mouth[2] = Math.max(0.03, springs.mouthWidth.value * (1 - 0.25 * Math.abs(gazeX)) * (1 - Math.min(0.35, voice)));
    mouth[3] = springs.mouthCurve.value * (1 - 0.6 * clamp((open - 0.05) / 0.15));

    const size = clamp(springs.size.value, 0.5, 1.6);
    const squash = Math.sqrt(clamp(springs.squash.value, 0.8, 1.24));
    this.frame.mouthOpen = open;
    this.frame.roll = springs.roll.value;
    this.frame.scaleX = size / squash;
    this.frame.scaleY = size * squash;
    this.frame.x = springs.x.value;
    this.frame.y = springs.y.value;
    this.frame.light = clamp(springs.light.value);
    this.frame.dizzy = clamp(springs.dizzy.value);
    this.frame.presence = clamp(springs.presence.value);
  }
}
