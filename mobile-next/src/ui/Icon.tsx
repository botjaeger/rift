import { memo } from "react";
import type { ColorValue } from "react-native";
import Svg, { Path } from "react-native-svg";
import { ICONS, type IconName, type IconShape } from "./icons.data";

export type { IconName } from "./icons.data";

/** An icon's stroke on its 24 grid, and a dot's (`bold`). */
const STROKE = 1.5;
const DOT = 2.5;

/**
 * The app's one icon set (icons.data.ts), drawn in the colour given. Decorative: the control
 * around an icon carries its label.
 */
export const Icon = memo(function Icon({ name, size = 20, color }: { name: IconName; size?: number; color: ColorValue }) {
  const shape: IconShape = ICONS[name];
  return (
    <Svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke={color}
      strokeLinecap="round"
      strokeLinejoin="round"
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    >
      {shape.d ? <Path d={shape.d} strokeWidth={STROKE} /> : null}
      {shape.bold ? <Path d={shape.bold} strokeWidth={DOT} /> : null}
      {shape.fill ? <Path d={shape.fill} strokeWidth={STROKE} fill={color} /> : null}
    </Svg>
  );
});
