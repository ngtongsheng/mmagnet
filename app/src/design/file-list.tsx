// The files of a job: name and size.

import { Block, Stack } from "@ngtongsheng/design-system";
import "./base.css";
import "./file-list.css";

interface FileListProps {
  /** `name` is from a stranger; `size` is ready to show. */
  files: { name: string; size: string }[];
}

export function FileList({ files }: FileListProps) {
  return (
    <Block>
      <Stack as="ul" gap={8} className="ui-file-list">
        {files.map(({ name, size }) => (
          <li key={name}>
            <Stack as="span" direction="row" gap={8}>
              <span className="ui-file-list-name" title={name}>
                {name}
              </span>
              <span className="ui-file-list-size">{size}</span>
            </Stack>
          </li>
        ))}
      </Stack>
    </Block>
  );
}
