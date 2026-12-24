// Mock of the dictation commands (foundation stub; owner: dictation settings UI).
import type { Args } from "./clips";
import { fail } from "./bus";

export const dictationHandlers: Record<string, (args: Args) => unknown> = {
  dictation_state: () => {
    throw fail("unimplemented", "dictation_state");
  },
  dictation_toggle: () => {
    throw fail("unimplemented", "dictation_toggle");
  },
  dictation_cancel: () => {
    throw fail("unimplemented", "dictation_cancel");
  },
  dictation_repeat_last: () => {
    throw fail("unimplemented", "dictation_repeat_last");
  },
  dictation_try_start: () => {
    throw fail("unimplemented", "dictation_try_start");
  },
  dictation_try_stop: () => {
    throw fail("unimplemented", "dictation_try_stop");
  },
  dictation_mics: () => {
    throw fail("unimplemented", "dictation_mics");
  },
  dictation_mic_test: () => {
    throw fail("unimplemented", "dictation_mic_test");
  },
  dictation_models: () => {
    throw fail("unimplemented", "dictation_models");
  },
  dictation_model_download: () => {
    throw fail("unimplemented", "dictation_model_download");
  },
  dictation_model_pause: () => {
    throw fail("unimplemented", "dictation_model_pause");
  },
  dictation_model_cancel: () => {
    throw fail("unimplemented", "dictation_model_cancel");
  },
  dictation_model_delete: () => {
    throw fail("unimplemented", "dictation_model_delete");
  },
  dictation_models_folder: () => {
    throw fail("unimplemented", "dictation_models_folder");
  },
  dictation_engine_status: () => {
    throw fail("unimplemented", "dictation_engine_status");
  },
  dictation_engine_load: () => {
    throw fail("unimplemented", "dictation_engine_load");
  },
  dictation_engine_unload: () => {
    throw fail("unimplemented", "dictation_engine_unload");
  },
  dictation_trigger_record: () => {
    throw fail("unimplemented", "dictation_trigger_record");
  },
  dictation_key_status: () => {
    throw fail("unimplemented", "dictation_key_status");
  },
  dictation_key_set: () => {
    throw fail("unimplemented", "dictation_key_set");
  },
  dictation_key_clear: () => {
    throw fail("unimplemented", "dictation_key_clear");
  },
  dictation_key_test: () => {
    throw fail("unimplemented", "dictation_key_test");
  },
  dictation_polish_test: () => {
    throw fail("unimplemented", "dictation_polish_test");
  },
};
