// The VPN lock: one switch that finds the VPN by itself and acts at once, the other adapters behind "My VPN is not
// listed", and the check of what outsiders see. Nobody is asked before Check.

import { Button, Card, Dialog, Message, Paragraph, Stack, Switch } from "@ngtongsheng/design-system";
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
import { plug, shield } from "../design/icon.tsx";
import { PickRow } from "../design/pick-row.tsx";
import { HarmQuestion } from "./harm-question.tsx";
import { adapterState, adapterWarning, foundVpn } from "./vpn-adapters.ts";
import "./vpn-dialog.css";

const REPORT_TONES = { done: "done", held: "failed" } as const;
const SWITCH = "Lock to VPN";

const rowText = ({ connected, problem }: Adapter) => (connected ? (problem ?? "Connected") : "Not connected");

export function VpnDialog({ onClose }: { onClose: () => void }) {
  const [choices, setChoices] = useState<VpnChoices>();
  // The adapter of the lock, and the one last chosen by hand.
  const [saved, setSaved] = useState<string | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [hasSaved, setHasSaved] = useState(false);
  const [listOpen, setListOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const [checking, setChecking] = useState(false);
  // A report is about one adapter, so it is not shown once the lock has moved.
  const [report, setReport] = useState<LeakAnswer & { adapter: string | null }>();
  // What a Save had to say stays until the dialog is closed or saved again; a failed check says its own.
  const [warning, setWarning] = useState<string>();
  const [checkProblem, setCheckProblem] = useState<string>();

  useEffect(() => {
    vpnChoices().then(
      (answer) => {
        setChoices(answer);
        setSaved(answer.current);
        const locked = answer.adapters.find(({ name }) => name === answer.current);
        setListOpen(locked !== undefined && locked.kind !== null && locked.kind !== "vpn");
        setWarning(answer.problem ?? undefined);
      },
      (reason) => setWarning(problemText(reason)),
    );
  }, []);

  // An adapter that Windows does not list can be chosen only while the lock is on it.
  const adapters = choices?.adapters.filter(({ name, kind }) => kind !== null || name === saved) ?? [];
  const named = (name: string | null) => adapters.find((adapter) => adapter.name === name);
  const chosen = named(picked) ?? named(saved) ?? foundVpn(adapters);
  // Held without a name: there may be a lock.
  const locked = saved !== null || (choices?.held === true && !hasSaved);
  const vpns = adapters.filter(({ kind }) => kind === "vpn");
  const others = adapters.filter(({ kind }) => kind !== "vpn");
  // Also a single VPN gets its row once another adapter is chosen, as the way back to it.
  const vpnRows = vpns.length > 1 || chosen?.kind !== "vpn" ? vpns : [];
  const listOffered = others.length > 0 && named(saved)?.kind !== "vpn";

  const save = async (adapter: string | null) => {
    const outcome = await saveVpnLock(adapter);
    setPicked(adapter ?? saved);
    setSaved(adapter);
    setHasSaved(true);
    setReport(undefined);
    setCheckProblem(undefined);
    setWarning(outcome.stays ? outcome.sentence : undefined);
    setAsking(false);
  };

  const lockTo = async (adapter: string) => {
    setBusy(true);
    setWarning(undefined);
    try {
      await save(adapter);
    } catch (reason) {
      setWarning(problemText(reason));
    }
    setBusy(false);
  };

  const pick = (name: string) => {
    if (busy) return;
    if (!locked) return setPicked(name);
    if (name !== saved) void lockTo(name);
  };

  const flip = () => {
    // Turning a lock off asks first.
    if (locked) return setAsking(true);
    if (chosen) void lockTo(chosen.name);
  };

  const check = async () => {
    setChecking(true);
    setReport(undefined);
    setCheckProblem(undefined);
    try {
      setReport({ ...(await checkLeak()), adapter: saved });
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
        <Paragraph>Downloads would go on over the normal connection and show your address.</Paragraph>
      </HarmQuestion>
    );
  }

  const state = () => {
    if (!choices) return "";
    if (locked && saved === null) return "The lock holds all downloads.";
    return chosen ? adapterState(chosen) : "No VPN found. Connect yours first.";
  };
  const unusable = !choices || (!locked && !chosen);
  const chosenWarning = chosen && adapterWarning(chosen);
  const current = report?.adapter === saved ? report : undefined;
  const row = (adapter: Adapter) => (
    <PickRow
      key={adapter.name}
      icon={adapter.kind === "vpn" && adapter === chosen ? shield : plug}
      name={adapter.name}
      text={rowText(adapter)}
      tone={adapter.kind === "vpn" ? "done" : "warning"}
      selected={adapter === chosen}
      onPick={() => pick(adapter.name)}
    />
  );

  return (
    <Dialog
      title="VPN lock"
      size="wide"
      hint={<Paragraph>Downloads run only through your VPN, and stop when it drops.</Paragraph>}
      onClose={onClose}
      closesOutside={false}
      locked={busy}
      answers={
        <>
          {locked && (
            <Button
              tone="quiet"
              label={current ? "Check again" : "Check"}
              onClick={check}
              disabled={checking || busy}
            />
          )}
          <Button label="Close" onClick={onClose} disabled={busy} />
        </>
      }
    >
      <Stack direction="row" gap={8} align="center">
        <div className="vpn-lock-name" data-unusable={(choices !== undefined && unusable) || undefined}>
          <span className="vpn-lock-label">{SWITCH}</span>
          <span className="vpn-lock-state">{state()}</span>
        </div>
        <Switch label={SWITCH} on={locked} onFlip={flip} busy={busy} disabled={unusable} />
      </Stack>
      {(vpnRows.length > 0 || listOffered) && (
        <Stack gap={8}>
          {vpnRows.map(row)}
          {listOffered && (
            <PickRow
              icon="chevron-down"
              name="My VPN is not listed"
              text=""
              selected={false}
              expanded={listOpen}
              onPick={() => setListOpen(!listOpen)}
            />
          )}
          {listOffered && listOpen && others.map(row)}
        </Stack>
      )}
      {chosenWarning && <Message tone="waiting" lines={[chosenWarning]} />}
      {checking && <Paragraph tone="soft">Asking, this can take 10 s.</Paragraph>}
      {current &&
        // A check that could not tell stays white.
        (current.tone === "plain" ? (
          <div role="status">
            <Card title={current.title}>
              <Paragraph>{current.text}</Paragraph>
            </Card>
          </div>
        ) : (
          <Message tone={REPORT_TONES[current.tone]} title={current.title} lines={[current.text]} />
        ))}
      {[warning, checkProblem]
        .filter((problem) => problem !== undefined)
        .map((problem) => (
          <Message key={problem} tone="failed" lines={[problem]} />
        ))}
    </Dialog>
  );
}
