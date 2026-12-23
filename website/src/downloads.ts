export const repo = 'https://github.com/ahonn/markraft';
export const appStoreUrl = 'https://apps.apple.com/app/id6819551024';

/** The line shown under the download links. */
export const downloadNote = 'One-time purchase · macOS 13+ · Apple Silicon and Intel';

// Keep the existing event name, position and channel properties for analytics continuity.
// These classes count outbound clicks, not completed purchases.
export const downloadEvent = (position: 'hero' | 'footer' | 'page') =>
  `plausible-event-name=Download plausible-event-position=${position} plausible-event-channel=app-store`;
