// Magnet's own drawings, which the library has no icon for. The part that shows one sizes it.

import { Drawing, Icon, type IconSlot } from "@ngtongsheng/design-system";

export const shield = <Drawing path="M12 3.5l7 2.5v5.5c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z" size={16} />;
export const plug = <Drawing path="M9 4v5M15 4v5M7 9h10v3a5 5 0 01-10 0zM12 17v3" size={16} />;
export const hand = (
  <Drawing
    path="M8 12V6.5a1.5 1.5 0 013 0V11m0-6a1.5 1.5 0 013 0v6m0-4.5a1.5 1.5 0 013 0V14a6 6 0 01-6 6c-3 0-4.2-1.5-6.5-5.5L4 12.5a1.4 1.4 0 012.3-1.5L8 13"
    size={16}
  />
);
export const folderCheck = (
  <Drawing
    path="M3.5 7.5V18a1.5 1.5 0 001.5 1.5h14a1.5 1.5 0 001.5-1.5V9A1.5 1.5 0 0019 7.5h-7L10 5H5a1.5 1.5 0 00-1.5 1.5zM9 13.5l2.2 2.2 4-4"
    size={16}
  />
);

/** The library's icon by name, or one of the drawings above. */
export const drawn = (icon: IconSlot) => (typeof icon === "string" ? <Icon name={icon} /> : icon);
