// Module catalog for the mobile PWA. Icon values are names resolved by
// `icons.jsx` (zero MUI dependency, zero emojis).

export const MANAGE_META_IDS = ['stream_manager', 'set_default', 'edit_metadata'];
export const SYNC_MERGE_IDS = ['injection', 'custom_merge', 'sync_subs', 'sync_subs_mkv', 'internal_sync'];

// Modules that can convert audio tracks to Opus during muxing.
export const OPUS_MODULES = ['stream_manager', 'injection', 'custom_merge', 'internal_sync'];

// Modules that pair two media inputs (target + source).
export const TWO_INPUT_MODULES = ['injection', 'custom_merge', 'sync_subs_mkv'];

// Modules that edit MKV metadata in-place without producing muxed output.
export const IN_PLACE_MODULES = ['set_default', 'edit_metadata'];

const modules = [
  {
    id: 'stream_manager',
    title: 'Remove & Filter Tracks',
    desc: 'Remove unwanted audio or subtitle tracks from one video or a batch. Remux losslessly or optionally convert audio to Opus.',
    icon: 'format_list_bulleted',
    needs: ['video', 'output'],
    labels: ['Video File or Folder', '', 'Output Folder'],
  },
  {
    id: 'set_default',
    title: 'Set Default & Forced Flags',
    desc: 'Modify Default and Forced track metadata flags in MKV files directly without remuxing.',
    icon: 'flag',
    needs: ['video'],
    labels: ['Video File or Folder', '', ''],
  },
  {
    id: 'sync_subs',
    title: 'Sync Subtitle Files to Audio',
    desc: 'Automatically align external subtitle files (.srt, .ass) to video speech/audio with FFsubsync.',
    icon: 'subtitles',
    needs: ['video', 'sub', 'output'],
    labels: ['Video File or Folder', 'Subtitle File or Folder', 'Output Folder'],
  },
  {
    id: 'sync_subs_mkv',
    title: 'Extract & Sync Subs from MKV',
    desc: 'Extract subtitles from a Source MKV and realign them to the audio of a Target MKV.',
    icon: 'sync',
    needs: ['video', 'sub', 'output'],
    labels: ['Target Video File or Folder', 'Source Video File or Folder', 'Output Folder'],
  },
  {
    id: 'injection',
    title: 'Waveform Audio Sync & Merge',
    desc: 'Calculate audio waveform delay between source and target videos, synchronize tracks, and merge them losslessly.',
    icon: 'waves',
    needs: ['video', 'sub', 'output'],
    labels: ['Target File or Folder (High Quality)', 'Source File or Folder (Audio/Subs)', 'Output Folder'],
  },
  {
    id: 'custom_merge',
    title: 'Direct Track Merge (No Sync)',
    desc: 'Combine selected tracks from two videos or batches without re-syncing (direct lossless remux).',
    icon: 'merge_type',
    needs: ['video', 'sub', 'output'],
    labels: ['File or Folder A (Base Video)', 'File or Folder B (Additional Audio/Subs)', 'Output Folder'],
  },
  {
    id: 'internal_sync',
    title: 'Self-Sync Audio & Subtitles',
    desc: 'Synchronize audio tracks, subtitle tracks, or both within an existing video against reference audio/speech without external files.',
    icon: 'tune',
    needs: ['video', 'output'],
    labels: ['Video File or Folder', '', 'Output Folder'],
  },
  {
    id: 'edit_metadata',
    title: 'Edit Track Metadata (Batch)',
    desc: 'Modify audio or subtitle track language codes and track names in MKV files in-place without remuxing.',
    icon: 'edit_note',
    needs: ['video'],
    labels: ['Video File or Folder', '', ''],
  },
];

export function getModule(id) {
  return modules.find((mod) => mod.id === id) ?? null;
}

export default modules;