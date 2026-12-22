import * as m from "$shared/i18n/messages";

/** How an article can read. Native has the same lists, and refuses the rest. */
export const TEXT_SIZES = ["15", "17", "19", "21", "24", "28", "32"].map((value) => ({
  value,
  label: () => value,
}));

export const WIDTHS = [
  { value: "narrow", label: m.pref_reader_width_option_0 },
  { value: "medium", label: m.pref_reader_width_option_1 },
  { value: "wide", label: m.pref_reader_width_option_2 },
];

export const THEMES = [
  { value: "auto", label: m.pref_reader_theme_option_0 },
  { value: "light", label: m.pref_reader_theme_option_1 },
  { value: "sepia", label: m.pref_reader_theme_option_2 },
  { value: "dark", label: m.pref_reader_theme_option_3 },
];
