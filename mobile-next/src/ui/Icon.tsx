import { SymbolView, type SymbolViewProps } from "expo-symbols";
import type { ColorValue } from "react-native";

/**
 * The mockups' line icons as system symbols (SF Symbols on iOS, Material Symbols on Android
 * and web): the app draws no SVG. Decorative: the control around an icon carries its label.
 */
const ICONS = {
  computer: { ios: "desktopcomputer", android: "computer", web: "computer" },
  add: { ios: "plus", android: "add", web: "add" },
  back: { ios: "chevron.left", android: "arrow_back_ios_new", web: "arrow_back_ios_new" },
  forward: { ios: "chevron.right", android: "chevron_right", web: "chevron_right" },
  close: { ios: "xmark", android: "close", web: "close" },
  bell: { ios: "bell", android: "notifications", web: "notifications" },
  bellFill: { ios: "bell.fill", android: "notifications", web: "notifications" },
  bellOff: { ios: "bell.slash", android: "notifications_off", web: "notifications_off" },
  settings: { ios: "gearshape", android: "settings", web: "settings" },
  wrapOn: { ios: "return", android: "wrap_text", web: "wrap_text" },
  wrapOff: { ios: "text.alignleft", android: "format_align_left", web: "format_align_left" },
  textSize: { ios: "textformat.size", android: "format_size", web: "format_size" },
  search: { ios: "magnifyingglass", android: "search", web: "search" },
  folder: { ios: "folder", android: "folder", web: "folder" },
  branch: { ios: "arrow.triangle.branch", android: "fork_right", web: "fork_right" },
  // the prompt chips' glyphs (the desktop draws Nerd Font marks; the app draws no fonts of its own for them)
  diff: { ios: "plusminus", android: "difference", web: "difference" },
  user: { ios: "person", android: "person", web: "person" },
  laptop: { ios: "laptopcomputer", android: "laptop_mac", web: "laptop_mac" },
  code: { ios: "chevron.left.forwardslash.chevron.right", android: "code", web: "code" },
  pullRequest: { ios: "arrow.triangle.pull", android: "call_merge", web: "call_merge" },
  docker: { ios: "shippingbox", android: "deployed_code", web: "deployed_code" },
  calendar: { ios: "calendar", android: "calendar_today", web: "calendar_today" },
  clock: { ios: "clock", android: "schedule", web: "schedule" },
  bolt: { ios: "bolt", android: "bolt", web: "bolt" },
  link: { ios: "link", android: "link", web: "link" },
  faceId: { ios: "faceid", android: "face", web: "face" },
  hourglass: { ios: "hourglass", android: "hourglass_top", web: "hourglass_top" },
  keyboard: { ios: "keyboard", android: "keyboard", web: "keyboard" },
  run: { ios: "arrow.up", android: "arrow_upward", web: "arrow_upward" },
  // the terminal's ↓: back to the newest output
  toEnd: { ios: "arrow.down", android: "arrow_downward", web: "arrow_downward" },
  // Find's ↑ ↓: the previous and the next match
  previous: { ios: "arrow.up", android: "arrow_upward", web: "arrow_upward" },
  next: { ios: "arrow.down", android: "arrow_downward", web: "arrow_downward" },
  scan: { ios: "qrcode.viewfinder", android: "qr_code_scanner", web: "qr_code_scanner" },
  // a pane's avatar and the Terminal view switch
  terminal: { ios: "apple.terminal", android: "terminal", web: "terminal" },
  // the key row's keys (the UxKeys board)
  backspace: { ios: "delete.left", android: "backspace", web: "backspace" },
  deleteKey: { ios: "delete.right", android: "backspace", web: "backspace" },
  paste: { ios: "doc.on.clipboard", android: "content_paste", web: "content_paste" },
  photo: { ios: "photo", android: "image", web: "image" },
  camera: { ios: "camera", android: "photo_camera", web: "photo_camera" },
  enter: { ios: "return.left", android: "keyboard_return", web: "keyboard_return" },
  newLine: { ios: "text.append", android: "wrap_text", web: "wrap_text" },
  newTab: { ios: "plus.rectangle", android: "add_box", web: "add_box" },
  newPane: { ios: "rectangle.split.2x1", android: "vertical_split", web: "vertical_split" },
  // the pane's ⋯ menu: Close pane, Select all output
  closePane: { ios: "xmark.rectangle", android: "disabled_by_default", web: "disabled_by_default" },
  selectAll: { ios: "list.bullet", android: "format_list_bulleted", web: "format_list_bulleted" },
  hideKeyboard: { ios: "keyboard.chevron.compact.down", android: "keyboard_hide", web: "keyboard_hide" },

  chevronDown: { ios: "chevron.down", android: "expand_more", web: "expand_more" },
  // a ⌄ whose menu or sheet is open points up
  chevronUp: { ios: "chevron.up", android: "expand_less", web: "expand_less" },
  // the computer menu's Connection row
  wifi: { ios: "wifi", android: "wifi", web: "wifi" },
  globe: { ios: "globe", android: "language", web: "language" },
  // the tab row's ‹ ›: one shape both ways (back and forward differ on Android)
  chevronLeft: { ios: "chevron.left", android: "chevron_left", web: "chevron_left" },
  chevronRight: { ios: "chevron.right", android: "chevron_right", web: "chevron_right" },
  more: { ios: "ellipsis", android: "more_horiz", web: "more_horiz" },
  // the key row's arrows nub (the PaneKeysShell board's four-way arrows)
  arrows: { ios: "arrow.up.and.down.and.arrow.left.and.right", android: "open_with", web: "open_with" },
  // All tabs (This pane's row)
  grid: { ios: "square.grid.2x2", android: "grid_view", web: "grid_view" },
  copy: { ios: "doc.on.doc", android: "content_copy", web: "content_copy" },
  edit: { ios: "pencil", android: "edit", web: "edit" },
  stop: { ios: "stop.fill", android: "stop", web: "stop" },
  // a docked question (the UxAsk board)
  warning: { ios: "exclamationmark.triangle", android: "warning", web: "warning" },
  rerun: { ios: "arrow.clockwise", android: "refresh", web: "refresh" },
  file: { ios: "doc", android: "description", web: "description" },
  check: { ios: "checkmark", android: "check", web: "check" },
  lock: { ios: "lock", android: "lock", web: "lock" },
  // the Switcher's Arrange rows and a pinned tab
  grip: { ios: "line.3.horizontal", android: "drag_indicator", web: "drag_indicator" },
  pin: { ios: "pin.fill", android: "push_pin", web: "push_pin" },
  // the key row's modifiers, from the one icon set like every other symbol on a key
  control: { ios: "control", android: "keyboard_control_key", web: "keyboard_control_key" },
  option: { ios: "option", android: "keyboard_option_key", web: "keyboard_option_key" },
  shift: { ios: "shift", android: "shift", web: "shift" },
} as const satisfies Record<string, SymbolViewProps["name"]>;

export type IconName = keyof typeof ICONS;

export function Icon({ name, size = 18, color, weight }: { name: IconName; size?: number; color: ColorValue; weight?: SymbolViewProps["weight"] }) {
  return (
    <SymbolView
      name={ICONS[name]}
      size={size}
      tintColor={color}
      weight={weight}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    />
  );
}
