// What a test that runs a component in a bare context gets for `ui/theme`: the palette hooks
// over the phone's Dark palette (palette.ts is free of React Native), the faces as plain names.
import { PHONE_DARK } from "../../src/themes.phone";
import { paletteFrom, type Palette } from "../../src/ui/palette";
import { radius, space, typeScale } from "../../src/ui/scale";

export const stubColors: Palette = paletteFrom(PHONE_DARK);

export const themeStub = {
  makeStyles: (factory: (c: Palette) => object) => () => factory(stubColors),
  useColors: () => stubColors,
  fromPalette:
    <T>(make: (c: Palette) => T) =>
    (c: Palette) =>
      make(c),
  PaletteProvider: "PaletteProvider",
  paletteOf: () => stubColors,
  tint: (hex: string, alpha: number) => `${hex.slice(0, 7)}${alpha.toString(16).padStart(2, "0")}`,
  ui: () => "ui",
  mono: "mono",
  monoMedium: "monoMedium",
  monoSemibold: "monoSemibold",
  monoBold: "monoBold",
  radius,
  space,
  font: typeScale((weight) => `ui${weight}`, "mono", "monoMedium"),
  TOUCH: 44,
  CONTROL_FONT_SCALE: 1.35,
  TEXT_FONT_SCALE: 2,
  STACK_FONT_SCALE: 1.6,
  DOCKED_FONT_SCALE: 2,
  // the default text size: rows keep their buttons beside the text
  useStacked: () => false,
  useIconScale: () => 1,
};
