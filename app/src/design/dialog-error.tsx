// What went wrong, inside a dialog.

import { Card } from "@ngtongsheng/design-system";
import "./base.css";
import "./dialog-error.css";

export function DialogError({ children }: { children: string }) {
  return (
    <div role="alert" className="ui-dialog-error">
      <Card hue="coral">{children}</Card>
    </div>
  );
}
