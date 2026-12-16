import { GLYPH_SIZE, GLYPHS } from "./glyphs";
import type { Ripple } from "./ripple";

/** От еле видного следа до яркой буквы; последний уровень — белая голова струи. */
const COLORS: Record<Ripple["tint"], string[]> = {
  green: ["#003112", "#00511e", "#00752c", "#009c3c", "#00c750", "#25f26d", "#e2ffe9"],
  red: ["#3a0402", "#640804", "#930f08", "#c4180d", "#ee2a1b", "#ff5a49", "#fff0ee"],
  blue: ["#02143c", "#052766", "#0a3d98", "#1256cb", "#2a78f5", "#6ba6ff", "#eef5ff"],
};
const TINTS = Object.keys(COLORS) as Ripple["tint"][];
const HEAD = COLORS.green.length;
/** Буква-пятно: размытая и яркая, такие мерцают внутри струй. */
const HOT = HEAD + 1;
const TICK_MS = 50;
/** За столько шагов круг света проходит весь холст: 0,6 секунды. */
const RIPPLE_TICKS = 12;

export interface RainOptions {
  /** Сторона клетки в пикселях CSS. */
  cell: number;
  /** Сколько струй приходится на столбец. */
  density: number;
  /** Нижняя яркость клетки, 0–1. Больше нуля — поле без пустот. */
  floor?: number;
}

interface Drop {
  column: number;
  row: number;
  speed: number;
  length: number;
}

export interface Rain {
  setSpeed(speed: number): void;
  /** Меняет число струй на ходу: лишние допадывают, новые входят сверху. */
  setDensity(density: number): void;
  /** Круг света расходится от точки холста и красит код на своём пути. */
  ripple(x: number, y: number, tint: Ripple["tint"]): void;
  destroy(): void;
}

function buildAtlas(size: number, tint: Ripple["tint"]): HTMLCanvasElement {
  const levels = COLORS[tint];
  const atlas = document.createElement("canvas");
  atlas.width = size * GLYPHS.length;
  atlas.height = size * (HOT + 1);
  const ctx = atlas.getContext("2d")!;
  // Точка целая, иначе тонкие знаки мылятся
  const dot = Math.max(1, Math.floor(size / GLYPH_SIZE));
  const inset = Math.floor((size - dot * GLYPH_SIZE) / 2);

  for (let level = 1; level <= HOT; level++) {
    const hot = level === HOT;
    const color = hot ? levels[4] : levels[level - 1];
    GLYPHS.forEach((glyph, index) => {
      ctx.save();
      ctx.beginPath();
      ctx.rect(index * size, level * size, size, size);
      ctx.clip();
      ctx.fillStyle = color;
      if (hot || level >= HEAD - 1) {
        ctx.shadowColor = levels[5];
        ctx.shadowBlur = size * (hot ? 0.5 : 0.36);
      }
      // Свечение складывается с каждым проходом
      for (let pass = hot || level === HEAD ? 2 : 1; pass > 0; pass--) {
        glyph.forEach((row, y) => {
          for (let x = 0; x < row.length; x++) {
            if (row[x] === "#") {
              ctx.fillRect(index * size + inset + x * dot, level * size + inset + y * dot, dot, dot);
            }
          }
        });
      }
      ctx.restore();
    });
  }
  return atlas;
}

/**
 * Дождь кода. Знаки стоят на месте, по столбцам идут только волны яркости. За шаг
 * перерисовываются лишь клетки, у которых сменился знак или уровень, поэтому
 * большой экран почти ничего не стоит.
 */
export function createRain(canvas: HTMLCanvasElement, { cell, density: initial, floor = 0 }: RainOptions): Rain {
  const ctx = canvas.getContext("2d", { alpha: false })!;
  const still = window.matchMedia("(prefers-reduced-motion: reduce)");

  let columns = 0;
  let rowCount = 0;
  let size = 0;
  let atlases: HTMLCanvasElement[] = [];
  let light = new Float32Array(0);
  let fade = new Float32Array(0);
  let glyph = new Uint8Array(0);
  let hot = new Uint8Array(0);
  let heads = new Uint8Array(0);
  let drawn = new Int16Array(0);
  let tints = new Uint8Array(0);
  let rings: { x: number; y: number; reach: number; tint: number }[] = [];
  let drops: Drop[] = [];
  let density = initial;
  let speed = 1;
  let frame = 0;
  let last = 0;
  let debt = 0;

  const anyGlyph = () => (Math.random() * GLYPHS.length) | 0;

  const launch = (drop: Drop, scattered: boolean) => {
    drop.column = (Math.random() * columns) | 0;
    drop.length = 14 + Math.random() * rowCount * 0.9;
    drop.speed = 0.22 + Math.random() * 0.5;
    drop.row = scattered ? Math.random() * rowCount * 1.5 - rowCount * 0.4 : -Math.random() * rowCount * 0.5;
  };

  const pass = (drop: Drop, row: number) => {
    if (row < 0 || row >= rowCount) return;
    const i = row * columns + drop.column;
    light[i] = 1;
    tints[i] = 0;
    fade[i] = drop.speed / drop.length;
    glyph[i] = anyGlyph();
    hot[i] = Math.random() < 0.07 ? 1 : 0;
  };

  const step = () => {
    heads.fill(0);
    for (let i = 0; i < light.length; i++) {
      if (light[i] > floor) light[i] = Math.max(floor, light[i] - fade[i] * speed);
      // Погасшая клетка снова зелёная, иначе цвет таблетки остался бы на ней
      else tints[i] = 0;
    }
    const wanted = Math.round(columns * density);
    for (const drop of drops) {
      const from = Math.floor(drop.row);
      drop.row += drop.speed * speed;
      const to = Math.floor(drop.row);
      for (let row = from + 1; row <= to; row++) pass(drop, row);
      if (to >= 0 && to < rowCount) heads[to * columns + drop.column] = 1;
      else if (to >= rowCount && drops.length <= wanted) launch(drop, false);
    }
    if (drops.length > wanted) drops = drops.filter((drop) => drop.row < rowCount);
    while (drops.length < wanted) {
      const drop: Drop = { column: 0, row: 0, speed: 1, length: 1 };
      launch(drop, false);
      drops.push(drop);
    }
    const far = Math.hypot(columns, rowCount);
    rings = rings.filter((ring) => ring.reach < far);
    for (const ring of rings) {
      ring.reach += far / RIPPLE_TICKS;
      for (let row = 0; row < rowCount; row++) {
        for (let column = 0; column < columns; column++) {
          const gap = ring.reach - Math.hypot(column - ring.x, row - ring.y);
          if (gap < 0 || gap > far / RIPPLE_TICKS) continue;
          const i = row * columns + column;
          light[i] = 1;
          fade[i] = 0.14 / speed;
          tints[i] = ring.tint;
          hot[i] = 0;
          if (Math.random() < 0.5) glyph[i] = anyGlyph();
        }
      }
    }
    // Мерцание: немного знаков меняется на месте
    for (let n = light.length * 0.006 * speed; n > 0; n--) {
      glyph[(Math.random() * glyph.length) | 0] = anyGlyph();
    }
  };

  const paint = () => {
    for (let i = 0; i < light.length; i++) {
      const value = light[i];
      const level =
        heads[i] ? HEAD
        : value <= 0.02 ? 0
        : hot[i] && value > 0.25 ? HOT
        : Math.min(HEAD - 1, 1 + Math.floor(value * (HEAD - 1)));
      const key = level === 0 ? 0 : tints[i] * 4096 + level * 256 + glyph[i];
      if (drawn[i] === key) continue;
      drawn[i] = key;
      const x = (i % columns) * size;
      const y = Math.floor(i / columns) * size;
      ctx.fillRect(x, y, size, size);
      if (level > 0) ctx.drawImage(atlases[tints[i]], glyph[i] * size, level * size, size, size, x, y, size, size);
    }
  };

  const loop = (now: number) => {
    frame = requestAnimationFrame(loop);
    debt += Math.min(200, now - last);
    last = now;
    if (debt < TICK_MS) return;
    while (debt >= TICK_MS) {
      debt -= TICK_MS;
      step();
    }
    paint();
  };

  const run = () => {
    cancelAnimationFrame(frame);
    if (document.hidden || still.matches) return;
    last = performance.now();
    frame = requestAnimationFrame(loop);
  };

  const resize = () => {
    const ratio = window.devicePixelRatio || 1;
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    const nextSize = Math.round(cell * ratio);
    const nextColumns = Math.ceil((width * ratio) / nextSize);
    const nextRows = Math.ceil((height * ratio) / nextSize);
    if (nextSize === size && nextColumns === columns && nextRows === rowCount) return;
    if (nextSize !== size) atlases = TINTS.map((tint) => buildAtlas(nextSize, tint));
    size = nextSize;
    columns = nextColumns;
    rowCount = nextRows;
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, canvas.width, canvas.height);

    const total = columns * rowCount;
    light = new Float32Array(total).fill(floor);
    fade = new Float32Array(total).fill(0.02);
    glyph = Uint8Array.from({ length: total }, anyGlyph);
    hot = new Uint8Array(total);
    heads = new Uint8Array(total);
    tints = new Uint8Array(total);
    drawn = new Int16Array(total);
    drops = Array.from({ length: Math.round(columns * density) }, () => {
      const drop: Drop = { column: 0, row: 0, speed: 1, length: 1 };
      launch(drop, true);
      // След за струёй есть уже на первом кадре
      for (let back = 0; back < drop.length; back++) {
        const row = Math.floor(drop.row) - back;
        if (row < 0 || row >= rowCount) continue;
        pass(drop, row);
        light[row * columns + drop.column] = 1 - back / drop.length;
      }
      return drop;
    });
    paint();
  };

  const observer = new ResizeObserver(resize);
  observer.observe(canvas);
  resize();
  run();
  document.addEventListener("visibilitychange", run);
  still.addEventListener("change", run);

  return {
    setSpeed(next) {
      speed = next;
    },
    setDensity(next) {
      density = next;
    },
    ripple(x, y, tint) {
      if (still.matches || document.hidden) return;
      rings.push({ x: x / cell, y: y / cell, reach: 0, tint: TINTS.indexOf(tint) });
    },
    destroy() {
      cancelAnimationFrame(frame);
      observer.disconnect();
      document.removeEventListener("visibilitychange", run);
      still.removeEventListener("change", run);
    },
  };
}
