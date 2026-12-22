/** Whether a picture of the page was asked for. The command asks here, and
 *  what takes the picture, loaded only then, answers. */
let wanted = $state(false);

export const pending = () => wanted;

export function ask() {
  wanted = true;
}

export function done() {
  wanted = false;
}
