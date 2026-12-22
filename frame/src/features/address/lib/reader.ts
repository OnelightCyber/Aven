import { reader } from "$domain/reader";
import * as notices from "$session/notice.svelte";
import * as m from "$shared/i18n/messages";

/** Shows the article of the page in front alone or leaves it, and says why
 *  it could not. */
export async function toggleReader() {
  const state = await reader.toggle();
  if (state === "nothing") notices.show(m.reader_nothing(), "reader");
  if (state === "too_large") notices.show(m.reader_too_large(), "reader");
  if (state === "unavailable") notices.show(m.reader_unavailable(), "reader");
}
