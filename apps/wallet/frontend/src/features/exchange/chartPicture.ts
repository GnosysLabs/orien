import type { Photo } from '../../services/community.ts';

/** The size of a shared chart's picture: 16:9, and one that ordinary photos don't come in, so
 *  chats know a chart by it and show it larger than a photo. Changing it makes charts already sent small. */
export const chartPicture = { width: 1616, height: 909 };
export const isChart = (pictures?: readonly Photo[] | null) => pictures?.length === 1
  && pictures[0]!.width === chartPicture.width && pictures[0]!.height === chartPicture.height;
