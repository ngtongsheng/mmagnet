// The VPN lock: "Off" and the adapters to choose from, Save, and the check of what outsiders see. Nothing is saved
// before Save, and nobody is asked before Check.

import { Button, Card, Dialog } from "@ngtongsheng/design-system";
import { useEffect, useState } from "react";
import {
  type Adapter,
  checkLeak,
  type LeakAnswer,
  problemText,
  saveVpnLock,
  type VpnChoices,
  vpnChoices,
} from "../api.ts";
import { DialogError } from "../design/dialog-error.tsx";
import { plug, shield } from "../design/icon.tsx";
import { Notice } from "../design/notice.tsx";
import { PickRow } from "../design/pick-row.tsx";
import { HarmQuestion } from "./harm-question.tsx";
import "./vpn-dialog.css";

/** A check that could not tell stays white. */
const REPORT_HUES = { done: "green", held: "coral", plain: undefined } as const;

const status = ({ connected, problem }: Adapter) => (connected ? (problem ?? "Connected") : "Not connected");

export function VpnDialog({ onClose }: { onClose: () => void }) {
  const [choices, setChoices] = useState<VpnChoices>();
  // Null is "Off".
  const [chosen, setChosen] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [hasSaved, setHasSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const [checking, setChecking] = useState(false);
  const [report, setReport] = useState<LeakAnswer>();
  // What a Save had to say stays until the dialog is closed or saved again; a failed check says its own.
  const [warning, setWarning] = useState<string>();
  const [checkProblem, setCheckProblem] = useState<string>();

  useEffect(() => {
    vpnChoices().then(
      (answer) => {
        setChoices(answer);
        setChosen(answer.current);
        setSaved(answer.current);
        setWarning(answer.problem ?? undefined);
      },
      (reason) => setWarning(problemText(reason)),
    );
  }, []);

  const save = async (adapter: string | null) => {
    const outcome = await saveVpnLock(adapter);
    if (!outcome.stays) return onClose();
    setSaved(adapter);
    setHasSaved(true);
    setReport(undefined);
    setWarning(outcome.sentence);
    setAsking(false);
  };

  const press = async () => {
    // Turning a lock off asks first. Held without a name: there may be one.
    if (chosen === null && (saved !== null || (choices?.held && !hasSaved))) return setAsking(true);
    setBusy(true);
    setWarning(undefined);
    try {
      await save(chosen);
    } catch (reason) {
      setWarning(problemText(reason));
    }
    setBusy(false);
  };

  const check = async () => {
    setChecking(true);
    setReport(undefined);
    setCheckProblem(undefined);
    try {
      setReport(await checkLeak());
    } catch (reason) {
      setCheckProblem(problemText(reason));
    }
    setChecking(false);
  };

  if (asking) {
    return (
      <HarmQuestion
        title="Turn the VPN lock off?"
        keep="Keep lock"
        label="Turn off"
        onConfirm={() => save(null)}
        onClose={() => setAsking(false)}
      >
        <Notice tone="plain">Downloads would go on over the normal connection and show your address.</Notice>
      </HarmQuestion>
    );
  }

  const unchanged = choices !== undefined && chosen === saved;

  return (
    <Dialog
      title="VPN lock"
      size="wide"
      onClose={onClose}
      locked={busy}
      answers={
        <>
          <Button tone="quiet" label={hasSaved ? "Close" : "Cancel"} onClick={onClose} disabled={busy} />
          <Button
            tone="quiet"
            label={report ? "Check again" : "Check"}
            onClick={check}
            disabled={!unchanged || checking || busy}
          />
          <Button label="Save" onClick={press} disabled={!choices || busy} />
        </>
      }
    >
      <Notice tone="plain">All traffic goes through one adapter, or none does.</Notice>
      <div className="vpn-adapters">
        <PickRow
          icon="close"
          name="Off, use the normal connection"
          text=""
          tone="idle"
          selected={choices !== undefined && chosen === null}
          onPick={() => setChosen(null)}
        />
        {choices?.adapters.map((adapter) => (
          <PickRow
            key={adapter.name}
            icon={adapter.name === chosen ? shield : plug}
            name={adapter.name}
            text={status(adapter)}
            tone="done"
            selected={adapter.name === chosen}
            onPick={() => setChosen(adapter.name)}
          />
        ))}
      </div>
      {checking && <Notice tone="soft">Asking, this can take 10 s.</Notice>}
      {/* A report is about the saved lock, so it is not shown beside another choice. */}
      {report && unchanged && (
        <div role="status">
          <Card hue={REPORT_HUES[report.tone]} title={report.title}>
            <Notice tone="plain">{report.text}</Notice>
          </Card>
        </div>
      )}
      {[warning, checkProblem]
        .filter((problem) => problem !== undefined)
        .map((problem) => (
          <DialogError key={problem}>{problem}</DialogError>
        ))}
    </Dialog>
  );
}
