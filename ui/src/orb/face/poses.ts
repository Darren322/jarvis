/**
 * What each feeling looks like: one row of numbers per pose. A pose names only
 * what differs from `REST`; springs carry the face from one row to the next.
 * Lengths are in radii of the core ring, and y points down.
 */

export interface Pose {
  /** The eyes: half width, half height, distance from the middle, and height. */
  readonly eyeWidth: number;
  readonly eyeHeight: number;
  readonly eyeGap: number;
  readonly eyeY: number;
  /** Size of the left and of the right eye. */
  readonly left: number;
  readonly right: number;
  /** How far the right eye is shut (a wink), 0 to 1. */
  readonly shut: number;
  /** The top lids, 0 to 1, what is added for the right one, and their slant: above 0 is cross. */
  readonly lid: number;
  readonly lidRight: number;
  readonly slant: number;
  /** The lower lid, 0 to 1, and the eyes' curve: above 0 is asleep, below 0 is laughing. */
  readonly cheek: number;
  readonly bend: number;
  /** The mouth: half width, curve (above 0 is a smile), how far open, and place. */
  readonly mouthWidth: number;
  readonly mouthCurve: number;
  readonly mouthOpen: number;
  readonly mouthX: number;
  readonly mouthY: number;
  /** Where it looks by itself, -1 to 1, and how much it follows a touch, 0 to 1. */
  readonly gazeX: number;
  readonly gazeY: number;
  readonly follow: number;
  /** The head: tilt in radians, size, squash (below 1 is flatter) and place. */
  readonly roll: number;
  readonly size: number;
  readonly squash: number;
  readonly x: number;
  readonly y: number;
  readonly light: number;
  /** Spirals in place of eyes, 0 to 1. */
  readonly dizzy: number;
  /** 0 when the face is gone, 1 when it is there. */
  readonly presence: number;
}

export const REST: Pose = {
  eyeWidth: 0.17, eyeHeight: 0.245, eyeGap: 0.385, eyeY: -0.05, left: 1, right: 1,
  shut: 0, lid: 0, lidRight: 0, slant: 0, cheek: 0, bend: 0,
  mouthWidth: 0.1, mouthCurve: 0.42, mouthOpen: 0, mouthX: 0, mouthY: 0.34,
  gazeX: 0, gazeY: 0, follow: 1,
  roll: 0, size: 1, squash: 1, x: 0, y: 0, light: 1, dizzy: 0, presence: 1,
};

export type PoseName =
  | 'idle' | 'bored' | 'asleep' | 'woken'
  | 'listening' | 'transcribing' | 'thinking' | 'speaking'
  | 'pleased' | 'giggle' | 'annoyed' | 'dizzy' | 'wince' | 'alarm' | 'puzzled'
  | 'wink' | 'purr' | 'sneeze' | 'proud'
  | 'sulk' | 'peek' | 'hungry' | 'gulp' | 'dance' | 'chase' | 'hidden';

export const POSES: Readonly<Record<PoseName, Partial<Pose>>> = {
  idle: {},
  bored: { lid: 0.5, lidRight: 0.04, eyeHeight: 0.2, mouthWidth: 0.09, mouthCurve: -0.12, mouthX: 0.05, squash: 0.95, y: 0.06, follow: 0.8, roll: -0.07, light: 0.85 },
  asleep: { eyeHeight: 0.03, bend: 0.42, eyeY: 0.03, mouthWidth: 0.05, mouthCurve: 0, mouthOpen: 0.055, mouthY: 0.33, light: 0.5, y: 0.1, squash: 0.94, follow: 0, roll: 0.12 },
  woken: { eyeWidth: 0.18, eyeHeight: 0.275, left: 1.05, right: 0.8, lidRight: 0.42, mouthWidth: 0.06, mouthOpen: 0.07, mouthCurve: 0, size: 1.05, roll: -0.1 },
  listening: { eyeWidth: 0.185, eyeHeight: 0.275, mouthWidth: 0.075, mouthCurve: 0.35, size: 1.07, roll: 0.13, follow: 0.35, gazeY: -0.02 },
  transcribing: { eyeHeight: 0.15, lid: 0.1, mouthWidth: 0.08, mouthCurve: 0.05, follow: 0 },
  thinking: { lid: 0.26, lidRight: 0.12, eyeHeight: 0.21, gazeX: 0.55, gazeY: -0.62, follow: 0, mouthWidth: 0.075, mouthCurve: -0.18, mouthX: 0.13, roll: -0.09 },
  speaking: { mouthWidth: 0.13, mouthCurve: 0.25, mouthOpen: 0.03, size: 1.02, follow: 0.4 },
  pleased: { eyeWidth: 0.195, eyeHeight: 0.23, cheek: 0.54, mouthWidth: 0.19, mouthCurve: 0.55, mouthY: 0.27, size: 1.06 },
  giggle: { eyeWidth: 0.195, eyeHeight: 0.22, cheek: 0.6, mouthWidth: 0.15, mouthCurve: 0.3, mouthOpen: 0.1, mouthY: 0.32, follow: 0.2 },
  annoyed: { lid: 0.44, slant: 0.34, mouthWidth: 0.11, mouthCurve: -0.05, follow: 0.8 },
  dizzy: { eyeWidth: 0.2, eyeHeight: 0.2, dizzy: 1, mouthWidth: 0.12, mouthOpen: 0.07, mouthCurve: -0.25, mouthY: 0.42, follow: 0 },
  wince: { eyeWidth: 0.18, eyeHeight: 0.15, lid: 0.32, slant: 0.5, cheek: 0.42, mouthWidth: 0.15, mouthCurve: -0.25, mouthOpen: 0.03, mouthY: 0.36, squash: 0.92, size: 0.95, follow: 0.3 },
  alarm: { eyeWidth: 0.195, eyeHeight: 0.3, eyeGap: 0.4, eyeY: -0.09, mouthWidth: 0.12, mouthOpen: 0.13, mouthCurve: 0, mouthY: 0.43, size: 1.03, follow: 0.9 },
  puzzled: { left: 1.18, right: 0.8, lidRight: 0.36, roll: 0.3, mouthWidth: 0.09, mouthCurve: -0.3, mouthX: 0.06, mouthY: 0.38, gazeX: 0.15, gazeY: -0.12, follow: 0.5 },
  wink: { shut: 0.9, mouthWidth: 0.14, mouthCurve: 0.5, mouthX: 0.05, roll: 0.12 },
  purr: { eyeWidth: 0.18, eyeHeight: 0.03, bend: -0.55, mouthWidth: 0.12, mouthCurve: 0.6, mouthY: 0.28, follow: 0.3, squash: 0.97 },
  sneeze: { eyeHeight: 0.03, bend: -0.2, mouthWidth: 0.08, mouthOpen: 0.08, y: -0.08, squash: 1.08, size: 1.03, gazeY: -0.4, follow: 0 },
  proud: { lid: 0.3, cheek: 0.3, mouthWidth: 0.15, mouthCurve: 0.4, mouthX: 0.05, gazeY: -0.25, roll: -0.08, follow: 0.2, size: 1.03 },
  sulk: { lid: 0.5, slant: 0.14, eyeHeight: 0.225, gazeX: -0.75, gazeY: 0.35, follow: 0, mouthWidth: 0.12, mouthCurve: -0.5, mouthY: 0.4, x: -0.08, y: 0.09, squash: 0.95, roll: 0.09, light: 0.8 },
  peek: { lid: 0.44, lidRight: -0.2, slant: 0.1, eyeHeight: 0.225, gazeX: 0.8, gazeY: -0.1, follow: 0, mouthWidth: 0.11, mouthCurve: -0.45, mouthY: 0.4, x: -0.05, y: 0.08, squash: 0.95, roll: 0.05, light: 0.85 },
  hungry: { eyeWidth: 0.16, eyeHeight: 0.21, eyeY: -0.24, eyeGap: 0.36, mouthWidth: 0.27, mouthOpen: 0.24, mouthCurve: 0.05, mouthY: 0.36, size: 1.12, follow: 0.8 },
  gulp: { eyeHeight: 0.19, cheek: 0.6, mouthWidth: 0.05, mouthCurve: 0, mouthY: 0.3, size: 0.97, squash: 0.85 },
  dance: { eyeWidth: 0.195, eyeHeight: 0.22, cheek: 0.6, mouthWidth: 0.15, mouthCurve: 0.3, mouthOpen: 0.1, mouthY: 0.32, follow: 0.2 },
  chase: { eyeWidth: 0.18, eyeHeight: 0.26, mouthWidth: 0.08 },
  hidden: { eyeHeight: 0.03, size: 0.5, y: 0.3, follow: 0, presence: 0 },
};

/** How long it chases the light that runs round its ring, in seconds: a little over three rounds. */
export const CHASE_SECONDS = 3.8;
/** The light's speed at the start, in radians a second, and how much faster it gets each second. */
const CHASE_SPEED = 2.2;
const CHASE_HASTE = 0.85;

/** Where that light is after `seconds`, as an angle: 0 is to the right, and it goes clockwise. */
export function chaseAngle(seconds: number): number {
  return (CHASE_SPEED + CHASE_HASTE * seconds) * seconds;
}

/** Where the head goes `seconds` into a dance: it sways, tilts and hops. */
export function danceStep(seconds: number): { readonly x: number; readonly y: number; readonly roll: number } {
  return { x: Math.sin(seconds * 4.5) * 0.3, y: -Math.abs(Math.sin(seconds * 9)) * 0.2, roll: Math.sin(seconds * 9) * 0.45 };
}
