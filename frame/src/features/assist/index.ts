export { translate, translationAsks, translationFor } from "./lib/page-translation.svelte";
export const loadPageTranslation = () => import("./components/PageTranslation.svelte");
export const loadAssistPanel = () => import("./components/AssistPanel.svelte");
export const loadPageStyles = () => import("./components/PageStyles.svelte");
