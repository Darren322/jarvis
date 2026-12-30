/**
 * Pictures for the preview of a search, drawn here: at the sizes and in the
 * quality of Google's small copies, so their softness on the screen is real.
 */

type Draw = (pen: CanvasRenderingContext2D, width: number, height: number) => void;

function sky(pen: CanvasRenderingContext2D, width: number, height: number, ...colors: readonly string[]): void {
  const fill = pen.createLinearGradient(0, 0, 0, height);
  colors.forEach((color, index) => fill.addColorStop(index / (colors.length - 1), color));
  pen.fillStyle = fill;
  pen.fillRect(0, 0, width, height);
}

function shape(pen: CanvasRenderingContext2D, color: string, ...points: readonly (readonly [number, number])[]): void {
  pen.fillStyle = color;
  pen.beginPath();
  points.forEach(([x, y]) => pen.lineTo(x, y));
  pen.fill();
}

function disc(pen: CanvasRenderingContext2D, color: string, x: number, y: number, radius: number): void {
  pen.fillStyle = color;
  pen.beginPath();
  pen.arc(x, y, radius, 0, 2 * Math.PI);
  pen.fill();
}

function ridge(pen: CanvasRenderingContext2D, color: string, width: number, height: number, top: number, waves: number): void {
  const points = Array.from({ length: 41 }, (_, step): [number, number] => {
    const x = step / 40;
    return [x * width, height * (top + 0.09 * Math.sin(waves * x * 6 + waves) + 0.03 * Math.sin(x * 37 + waves))];
  });
  shape(pen, color, [0, height], ...points, [width, height]);
}

const palace: Draw = (pen, w, h) => {
  sky(pen, w, h, '#7fb4dd', '#dfeaf0');
  ridge(pen, '#6d8a72', w, h, 0.52, 1.3);
  pen.fillStyle = '#c9b79a';
  pen.fillRect(0, h * 0.82, w, h * 0.18);
  for (const [top, half] of [[0.3, 0.27], [0.5, 0.38]] as const) {
    pen.fillStyle = '#8f2f2a';
    pen.fillRect(w * (0.5 - half * 0.8), h * (top + 0.11), w * half * 1.6, h * 0.22);
    pen.fillStyle = '#2f6b5c';
    pen.fillRect(w * (0.5 - half * 0.8), h * (top + 0.1), w * half * 1.6, h * 0.035);
    shape(pen, '#39424a', [w * (0.5 - half), h * (top + 0.1)], [w * (0.5 - half * 0.66), h * top], [w * (0.5 + half * 0.66), h * top], [w * (0.5 + half), h * (top + 0.1)]);
  }
};

const food: Draw = (pen, w, h) => {
  sky(pen, w, h, '#5b3a26', '#7d5233');
  const r = Math.min(w, h) * 0.42;
  disc(pen, '#1d1a1c', w / 2, h / 2, r);
  disc(pen, '#c25a26', w / 2, h / 2, r * 0.86);
  for (let index = 0; index < 9; index += 1) {
    pen.strokeStyle = index % 2 === 0 ? '#f0cf8d' : '#e2b56c';
    pen.lineWidth = r * 0.07;
    pen.beginPath();
    pen.arc(w / 2 - r * 0.15, h / 2 + r * (0.5 - index * 0.09), r * 0.5, 3.6, 5.8);
    pen.stroke();
  }
  disc(pen, '#fbf4e6', w / 2 + r * 0.34, h / 2 - r * 0.22, r * 0.27);
  disc(pen, '#f0a02c', w / 2 + r * 0.34, h / 2 - r * 0.22, r * 0.14);
  for (const [x, y] of [[-0.5, -0.35], [-0.3, 0.5], [0.45, 0.42], [0.05, -0.6]] as const) {
    disc(pen, '#5f9a3c', w / 2 + r * x, h / 2 + r * y, r * 0.08);
  }
};

const night: Draw = (pen, w, h) => {
  sky(pen, w, h, '#0c1230', '#3a2a5c', '#b0586a');
  for (let index = 0; index < 13; index += 1) {
    const tall = h * (0.2 + 0.4 * Math.abs(Math.sin(index * 2.3)));
    pen.fillStyle = index % 2 === 0 ? '#141a33' : '#1d2444';
    pen.fillRect((index * w) / 13, h - tall, w / 13 + 1, tall);
    pen.fillStyle = '#f7d78a';
    for (let light = 0; light < 7; light += 1) {
      pen.fillRect((index * w) / 13 + 3 + ((light * 5) % (w / 13 - 6)), h - tall + 6 + light * 11, 2, 3);
    }
  }
  shape(pen, '#d9dce6', [w * 0.62, h * 0.62], [w * 0.635, h * 0.12], [w * 0.65, h * 0.62]);
};

const island: Draw = (pen, w, h) => {
  sky(pen, w, h, '#f6c98a', '#f3e2c0', '#5fa7b8');
  disc(pen, '#fff2cf', w * 0.7, h * 0.3, h * 0.09);
  ridge(pen, '#47685f', w, h, 0.5, 0.8);
  pen.fillStyle = '#2f8a9c';
  pen.fillRect(0, h * 0.62, w, h * 0.38);
  ridge(pen, '#e8d3a2', w, h, 0.88, 0.6);
};

const market: Draw = (pen, w, h) => {
  sky(pen, w, h, '#1c1420', '#3b2329');
  for (let index = 0; index < 22; index += 1) {
    const depth = 0.4 + ((index * 7) % 10) / 14;
    disc(pen, ['#ff9d3c', '#ffcb5e', '#ff6b4a'][index % 3] ?? '#ff9d3c', w * (((index * 37) % 100) / 100), h * (0.08 + 0.42 * (((index * 53) % 100) / 100)), h * 0.045 * depth * 1.6);
  }
  for (let index = 0; index < 9; index += 1) {
    const x = w * (index / 8);
    disc(pen, '#0d0a10', x, h * 0.7, h * 0.055);
    pen.fillStyle = '#0d0a10';
    pen.fillRect(x - h * 0.07, h * 0.75, h * 0.14, h * 0.25);
  }
};

const autumn: Draw = (pen, w, h) => {
  sky(pen, w, h, '#b9d3e4', '#f1ead8');
  ['#8ba0ab', '#a56b3c', '#c4502c', '#7a2c1f'].forEach((color, index) => ridge(pen, color, w, h, 0.38 + index * 0.16, 1 + index * 0.45));
};

const DRAWINGS: readonly (readonly [Draw, width: number, height: number])[] = [
  [palace, 300, 168],
  [market, 275, 183],
  [food, 225, 225],
  [night, 183, 275],
  [island, 320, 158],
  [autumn, 259, 194],
];

const drawn = new Map<number, string>();

/** The address of a drawing; each number has its own, over and over. */
export function pretendPicture(number: number): string {
  const index = number % DRAWINGS.length;
  const known = drawn.get(index);
  if (known !== undefined) {
    return known;
  }
  const [draw, width, height] = DRAWINGS[index] ?? [palace, 300, 168];
  const canvas = document.createElement('canvas');
  Object.assign(canvas, { width, height });
  const pen = canvas.getContext('2d');
  if (pen !== null) {
    draw(pen, width, height);
  }
  const address = canvas.toDataURL('image/jpeg', 0.7);
  drawn.set(index, address);
  return address;
}

/** An address that gives no picture. */
export const BROKEN_PICTURE = 'data:image/jpeg;base64,AAAA';
