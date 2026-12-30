/** What the Orb says, in words, under its face. A finger goes through it. */
import { CORE_RING_RADIUS } from './gl/backdrop';
import type { OrbPosition, OrbSize } from './Orb';
import './line.css';

/**
 * Room at the right of a full-size Orb for the timer strip and a gap, and as
 * much at its left, which the menu's sidebar covers, in pixels: a line is always
 * between them.
 */
const SIDE_ROOM = 184;
/** The gap between a line and the window's lower edge, in pixels. Under the small Orb a line reaches as far below the Orb. */
const GAP = 12;
/** The height of a line under a full-size Orb, in pixels: two rows. */
const FULL_HEIGHT = 66;

/** Where it stands. Under the small Orb there is no room, so it lies over the Orb's lower rim, right under the face. */
function lineBox({ width, height }: OrbSize, { left, top }: OrbPosition, isSmall: boolean) {
  if (isSmall) {
    const above = height * (0.5 + CORE_RING_RADIUS);
    return { left, top: top + above, width, height: height - above + GAP };
  }
  return { left: left + SIDE_ROOM, top: top + height - GAP - FULL_HEIGHT, width: width - 2 * SIDE_ROOM, height: FULL_HEIGHT };
}

export function Line({ text, size, position, isSmall }: {
  readonly text: string;
  readonly size: OrbSize;
  readonly position: OrbPosition;
  /** Beside a Panel. */
  readonly isSmall: boolean;
}) {
  return (
    <div className={isSmall ? 'orb-line orb-line-small' : 'orb-line'} style={lineBox(size, position, isSmall)} role="status">
      <p>{text}</p>
    </div>
  );
}
