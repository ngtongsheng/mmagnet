// The panel beside the tray icon: what downloads now, and Open, Pause all and Quit. It reads the queue only while it is
// on screen.

import { Button } from "@ngtongsheng/design-system";
import { useEffect, useState } from "react";
import {
  fitPanel,
  followPanel,
  openMain,
  parseReadError,
  problemText,
  type Queue,
  quitApp,
  readQueue,
  runJobCommand,
} from "../api.ts";
import { Panel } from "../design/panel.tsx";
import { Paragraph } from "../design/paragraph.tsx";
import { TransferRow } from "../design/transfer-row.tsx";
import { followQueue } from "../use-queue.ts";
import { pausable, trayView } from "./tray-view.ts";

export function TrayPanel() {
  const [shown, setShown] = useState(false);
  const [queue, setQueue] = useState<Queue>();
  const [readProblem, setReadProblem] = useState<string>();
  const [pauseProblem, setPauseProblem] = useState<string>();
  const [pausing, setPausing] = useState(false);

  useEffect(() => followPanel(setShown), []);
  useEffect(() => {
    if (!shown) {
      setPauseProblem(undefined);
      return;
    }
    return followQueue(
      readQueue,
      (answer) => {
        setQueue(answer);
        setReadProblem(undefined);
      },
      (error) => setReadProblem(parseReadError(error).message),
    ).end;
  }, [shown]);
  // The window is as tall as the page.
  useEffect(() => {
    const root = document.getElementById("root");
    if (!root) return;
    const observer = new ResizeObserver(() => fitPanel(root.offsetHeight));
    observer.observe(root);
    return () => observer.disconnect();
  }, []);

  const jobs = queue?.jobs ?? [];
  const view = queue && trayView(jobs);
  const picked = pausable(jobs);
  const pauseAll = async () => {
    setPausing(true);
    let failed: string | undefined;
    // One after another, in their order. One that cannot be paused any more leaves the others to be.
    for (const id of picked) {
      try {
        await runJobCommand("pause_job", id);
      } catch (reason) {
        failed ??= problemText(reason);
      }
    }
    setPauseProblem(failed);
    setPausing(false);
  };
  const problem = readProblem ?? pauseProblem;

  return (
    <Panel
      title="Magnet"
      aside={view?.speed}
      actions={
        <>
          <Button size="small" label="Open" onClick={openMain} />
          <Button
            size="small"
            tone="quiet"
            label="Pause all"
            onClick={pauseAll}
            disabled={pausing || picked.length === 0}
          />
          <Button size="small" tone="quiet" label="Quit" onClick={quitApp} />
        </>
      }
    >
      {problem && (
        <div role="alert">
          <Paragraph tone="plain">{problem}</Paragraph>
        </div>
      )}
      {view?.rows.map(({ id, ...row }) => (
        <TransferRow key={id} {...row} />
      ))}
      {view?.note && <Paragraph tone="soft">{view.note}</Paragraph>}
    </Panel>
  );
}
