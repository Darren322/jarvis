/** One damped spring: a number that moves to its target with some life in it. */

/** The longest step it integrates at once, in seconds; a slower frame is cut into several. */
const MAX_SUBSTEP = 1 / 120;

export class Spring {
  value: number;
  target: number;
  velocity = 0;
  readonly #speed: number;
  readonly #damping: number;

  /** `speed` is in radians a second. A `damping` of 1 settles without overshoot; less than 1 bounces. */
  constructor(value: number, speed: number, damping: number) {
    this.value = value;
    this.target = value;
    this.#speed = speed;
    this.#damping = damping;
  }

  step(dt: number): void {
    const steps = Math.max(1, Math.ceil(dt / MAX_SUBSTEP));
    const h = dt / steps;
    for (let index = 0; index < steps; index += 1) {
      const pull = this.#speed * this.#speed * (this.target - this.value);
      this.velocity += (pull - 2 * this.#damping * this.#speed * this.velocity) * h;
      this.value += this.velocity * h;
    }
  }

  /** At its target at once, and still. */
  snap(): void {
    this.value = this.target;
    this.velocity = 0;
  }
}
