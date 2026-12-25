// The gallery section of every part, under the name `design/` exports it with. A test fails for a part left out.

import type { ComponentType } from "react";
import {
  CardStates,
  DropAreaStates,
  EmptyAreaStates,
  FigureStates,
  FileListStates,
  HeadingStates,
  NoticeBarStates,
  NoticeStates,
  PanelStates,
  StatusLineStates,
} from "./boxes.tsx";
import { DialogErrorStates, FilterCardStates, SettingRowStates, StepperStates } from "./controls.tsx";
import { PickRowStates, TickRowStates } from "./fields.tsx";
import { CheckpointStates, JobRowStates, SpeedCurveStates, StateIconStates, TransferRowStates } from "./jobs.tsx";

export const PARTS = {
  Card: CardStates,
  Heading: HeadingStates,
  Notice: NoticeStates,
  NoticeBar: NoticeBarStates,
  DialogError: DialogErrorStates,
  StateIcon: StateIconStates,
  FilterCard: FilterCardStates,
  JobRow: JobRowStates,
  Figure: FigureStates,
  SpeedCurve: SpeedCurveStates,
  Checkpoint: CheckpointStates,
  FileList: FileListStates,
  StatusLine: StatusLineStates,
  EmptyArea: EmptyAreaStates,
  DropArea: DropAreaStates,
  PickRow: PickRowStates,
  TickRow: TickRowStates,
  Stepper: StepperStates,
  SettingRow: SettingRowStates,
  Panel: PanelStates,
  TransferRow: TransferRowStates,
} satisfies Record<string, ComponentType>;
