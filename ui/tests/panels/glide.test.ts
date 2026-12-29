import { expect, test } from 'vitest';
import { Glide } from '../../src/panels/glide';

/** A list that can scroll 100 px and keeps whole pixels only, as a browser does at this screen's density. */
function list(): HTMLElement {
  const element = document.createElement('ul');
  let top = 0;
  Object.defineProperty(element, 'scrollTop', {
    get: () => top,
    set: (value: number) => (top = Math.min(100, Math.max(0, Math.round(value)))),
  });
  return element;
}

test('the parts of a pixel that a list drops do not add up over a drag', () => {
  const element = list();
  const glide = new Glide();
  glide.grab(element);
  for (let step = 0; step < 12; step += 1) {
    glide.by(5.5);
  }
  expect(element.scrollTop).toBe(66);
});

test('a finger that comes back from past the end scrolls back at once', () => {
  const element = list();
  const glide = new Glide();
  glide.grab(element);
  glide.by(400);
  glide.by(-10);
  expect(element.scrollTop).toBe(90);
});

test('it runs on after the finger lifts, slows down and stops', () => {
  const element = list();
  const glide = new Glide();
  glide.grab(element);
  glide.release(200);
  let frames = 0;
  while (glide.step(1 / 60) && frames < 600) {
    frames += 1;
  }
  expect([element.scrollTop > 40, element.scrollTop < 60, glide.isMoving]).toEqual([true, true, false]);
  expect(frames).toBeLessThan(60);
});

test('at the end it stops at once', () => {
  const element = list();
  const glide = new Glide();
  glide.grab(element);
  glide.by(100);
  glide.release(5000);
  glide.step(1 / 60);
  expect([glide.step(1 / 60), element.scrollTop]).toEqual([false, 100]);
});

test('without a list nothing moves', () => {
  const glide = new Glide();
  glide.grab(null);
  expect(glide.by(10)).toBe(false);
});
