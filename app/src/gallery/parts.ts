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
import {
  ButtonStates,
  FilterCardStates,
  IconButtonStates,
  IconStates,
  StepperStates,
  SwitchStates,
} from "./controls.tsx";
import { DialogStates } from "./dialog.tsx";
import { PickRowStates, TextFieldStates, TickRowStates } from "./fields.tsx";
import {
  CheckpointStates,
  JobRowStates,
  ProgressBarStates,
  SpeedCurveStates,
  StateIconStates,
  TransferRowStates,
} from "./jobs.tsx";

export const PARTS = {
  Icon: IconStates,
  Button: ButtonStates,
  IconButton: IconButtonStates,
  Card: CardStates,
  Heading: HeadingStates,
  ProgressBar: ProgressBarStates,
  Notice: NoticeStates,
  NoticeBar: NoticeBarStates,
  Dialog: DialogStates,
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
  TextField: TextFieldStates,
  PickRow: PickRowStates,
  TickRow: TickRowStates,
  Stepper: StepperStates,
  Switch: SwitchStates,
  Panel: PanelStates,
  TransferRow: TransferRowStates,
} satisfies Record<string, ComponentType>;
