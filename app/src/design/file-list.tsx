// The files of a job: name and size.

import { Card } from "./card.tsx";
import "./base.css";
import "./file-list.css";

interface FileListProps {
  /** `name` is from a stranger; `size` is ready to show. */
  files: { name: string; size: string }[];
}

export function FileList({ files }: FileListProps) {
  return (
    <Card tone="group" className="ui-file-list">
      <ul>
        {files.map(({ name, size }) => (
          <li key={name}>
            <span className="ui-file-list-name" title={name}>
              {name}
            </span>
            <span className="ui-file-list-size">{size}</span>
          </li>
        ))}
      </ul>
    </Card>
  );
}
