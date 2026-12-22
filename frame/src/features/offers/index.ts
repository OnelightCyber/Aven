export { offerFor, offerToKeep } from "./lib/page-offers.svelte";
// The card is loaded with the first offer: it is no part of startup.
export const loadPageOffer = () => import("./components/PageOffer.svelte");
