import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Box,
  Button,
  Checkbox,
  Chip,
  Divider,
  FormControlLabel,
  IconButton,
  InputAdornment,
  MenuItem,
  TextField,
  Tooltip,
  Typography,
  useMediaQuery,
} from '@mui/material';
import ArrowBack from '@mui/icons-material/ArrowBack';
import CheckCircleOutlined from '@mui/icons-material/CheckCircleOutlined';
import ClearIcon from '@mui/icons-material/Clear';
import DarkModeOutlined from '@mui/icons-material/DarkModeOutlined';
import FolderOpenOutlined from '@mui/icons-material/FolderOpenOutlined';
import HeadphonesOutlined from '@mui/icons-material/HeadphonesOutlined';
import KeyOutlined from '@mui/icons-material/KeyOutlined';
import KeyboardOutlined from '@mui/icons-material/KeyboardOutlined';
import LightModeOutlined from '@mui/icons-material/LightModeOutlined';
import NotificationsActiveOutlined from '@mui/icons-material/NotificationsActiveOutlined';
import OpenInNewOutlined from '@mui/icons-material/OpenInNewOutlined';
import PlayArrow from '@mui/icons-material/PlayArrow';
import Settings from '@mui/icons-material/Settings';
import SettingsBrightnessOutlined from '@mui/icons-material/SettingsBrightnessOutlined';
import SystemUpdateAltOutlined from '@mui/icons-material/SystemUpdateAltOutlined';
import TuneOutlined from '@mui/icons-material/TuneOutlined';
import VisibilityOffOutlined from '@mui/icons-material/VisibilityOffOutlined';
import VisibilityOutlined from '@mui/icons-material/VisibilityOutlined';
import UpdateSettings from './UpdateSettings';
import ShortcutsCategoryPanel from './settings/ShortcutsCategoryPanel';
import { desktopBridge } from '../bridge';
import { DEFAULT_SHORTCUTS } from '../shortcuts';

const SETTINGS_CATEGORIES = [
  {
    id: 'general',
    label: 'General',
    description: 'Appearance, default output directory, and desktop notifications',
    icon: TuneOutlined,
  },
  {
    id: 'audio_subtitles',
    label: 'Audio & Subtitles',
    description: 'Opus transcoding, waveform audio sync, ffsubsync, and mpv preview',
    icon: HeadphonesOutlined,
  },
  {
    id: 'integrations',
    label: 'Integrations',
    description: 'OpenSubtitles.com API credentials shared with syncforge-cli',
    icon: KeyOutlined,
  },
  {
    id: 'shortcuts',
    label: 'Keyboard Shortcuts',
    description: 'Global hotkeys, module switching, and conflict resolution',
    icon: KeyboardOutlined,
  },
  {
    id: 'updates',
    label: 'System & Updates',
    description: 'External CLI tool detection and application updates',
    icon: SystemUpdateAltOutlined,
  },
];

function CategorySectionHeader({ title, subtitle, action }) {
  return (
    <Box
      sx={{
        display: 'flex',
        alignItems: 'flex-start',
        justifyContent: 'space-between',
        gap: 2,
        mb: 1.5,
      }}
    >
      <Box>
        <Typography variant="subtitle1" fontWeight={600} sx={{ fontSize: '0.95rem', lineHeight: 1.3 }}>
          {title}
        </Typography>
        {subtitle && (
          <Typography variant="caption" color="text.secondary" sx={{ fontSize: '0.75rem', display: 'block', mt: 0.25 }}>
            {subtitle}
          </Typography>
        )}
      </Box>
      {action}
    </Box>
  );
}

function SecretInputField({
  label,
  testId,
  value,
  placeholder,
  helperText,
  visible,
  onToggleVisible,
  onChange,
  onClear,
  toggleAriaLabel,
  clearAriaLabel,
  clearTooltip,
}) {
  return (
    <TextField
      label={label}
      data-testid={testId}
      type={visible ? 'text' : 'password'}
      size="small"
      fullWidth
      value={value}
      placeholder={placeholder}
      onChange={(e) => onChange(e.target.value.trim())}
      helperText={helperText}
      slotProps={{
        input: {
          endAdornment: (
            <InputAdornment position="end">
              <IconButton
                size="small"
                aria-label={toggleAriaLabel}
                onClick={onToggleVisible}
                edge="end"
                sx={{
                  p: 0.5,
                  color: 'text.secondary',
                  mr: value ? 0.5 : 0,
                }}
              >
                {visible ? (
                  <VisibilityOffOutlined sx={{ fontSize: 16 }} />
                ) : (
                  <VisibilityOutlined sx={{ fontSize: 16 }} />
                )}
              </IconButton>
              {value ? (
                <Tooltip title={clearTooltip} arrow>
                  <IconButton
                    size="small"
                    aria-label={clearAriaLabel}
                    onClick={onClear}
                    edge="end"
                    sx={{ p: 0.5, color: 'text.secondary' }}
                  >
                    <ClearIcon sx={{ fontSize: 16 }} />
                  </IconButton>
                </Tooltip>
              ) : null}
            </InputAdornment>
          ),
        },
      }}
      sx={{
        '& .MuiOutlinedInput-root': { height: 40 },
        '& .MuiFormHelperText-root': { fontSize: '0.72rem' },
      }}
    />
  );
}

function SettingToggleRow({
  title,
  description,
  icon: RowIcon,
  checked,
  onChange,
  disabled = false,
  divider = false,
}) {
  return (
    <Box
      sx={(theme) => ({
        borderBottom: divider ? '1px solid' : 'none',
        borderColor: 'divider',
        transition: 'background-color 0.1s ease',
        userSelect: 'none',
        '&:hover': {
          bgcolor: disabled
            ? 'transparent'
            : theme.palette.mode === 'light'
            ? 'rgba(15, 23, 42, 0.03)'
            : 'rgba(255, 255, 255, 0.03)',
        },
      })}
    >
      <FormControlLabel
        labelPlacement="start"
        disabled={disabled}
        control={
          <Checkbox
            size="small"
            checked={Boolean(checked)}
            onChange={(e) => {
              if (!disabled && onChange) {
                onChange(e.target.checked);
              }
            }}
            disabled={disabled}
            sx={{
              p: 0.75,
              color: 'text.secondary',
              '&.Mui-checked': {
                color: 'primary.main',
              },
            }}
          />
        }
        label={
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 0.25, pr: 2 }}>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75 }}>
              {RowIcon && <RowIcon sx={{ fontSize: 16, color: 'secondary.main' }} />}
              <Typography
                sx={{
                  fontSize: '0.84rem',
                  fontWeight: 600,
                  color: disabled ? 'text.disabled' : 'text.primary',
                  lineHeight: 1.3,
                }}
              >
                {title}
              </Typography>
            </Box>
            {description && (
              <Typography
                variant="caption"
                sx={{
                  color: disabled ? 'text.disabled' : 'text.secondary',
                  fontSize: '0.73rem',
                  lineHeight: 1.35,
                }}
              >
                {description}
              </Typography>
            )}
          </Box>
        }
        sx={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          width: '100%',
          m: 0,
          px: 2,
          py: 1.25,
          cursor: disabled ? 'default' : 'pointer',
          userSelect: 'none',
        }}
      />
    </Box>
  );
}

export default function SettingsView({
  onClose,
  settings,
  onChange,
  shortcuts = DEFAULT_SHORTCUTS,
  onShortcutsChange,
  initialCategory = 'general',
  onCategoryChange,
  updater,
  running = false,
}) {
  const validCategory = SETTINGS_CATEGORIES.some((c) => c.id === initialCategory)
    ? initialCategory
    : 'general';
  const [activeCategory, setActiveCategory] = useState(validCategory);
  const [prevInitialCategory, setPrevInitialCategory] = useState(initialCategory);
  const [showApiKey, setShowApiKey] = useState(false);
  const [showApiToken, setShowApiToken] = useState(false);
  const [shortcutSubDialogOpen, setShortcutSubDialogOpen] = useState(false);
  const [toolsStatus, setToolsStatus] = useState(null);
  const [navWidth, setNavWidth] = useState(() => {
    try {
      const saved = Number(localStorage.getItem('syncforge_settings_nav_width'));
      if (Number.isFinite(saved) && saved >= 180 && saved <= 380) return saved;
    } catch {
      // ignore storage errors
    }
    return 236;
  });
  const [isResizingNav, setIsResizingNav] = useState(false);
  const resizingNavRef = useRef(false);
  const bodyRef = useRef(null);
  const scrollRef = useRef(null);
  const prefersDark = useMediaQuery('(prefers-color-scheme: dark)', { noSsr: true });

  useEffect(() => {
    const onMouseMove = (e) => {
      if (!resizingNavRef.current || !bodyRef.current) return;
      const rect = bodyRef.current.getBoundingClientRect();
      const next = Math.min(380, Math.max(180, Math.round(e.clientX - rect.left)));
      setNavWidth(next);
    };
    const onMouseUp = () => {
      if (!resizingNavRef.current) return;
      resizingNavRef.current = false;
      setIsResizingNav(false);
      document.body.style.cursor = '';
      document.body.style.userSelect = '';
      document.body.style.webkitUserSelect = '';
      document.documentElement.style.cursor = '';
      document.documentElement.style.userSelect = '';
      document.documentElement.style.webkitUserSelect = '';
    };
    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
    return () => {
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('mouseup', onMouseUp);
    };
  }, []);

  useEffect(() => {
    try {
      localStorage.setItem('syncforge_settings_nav_width', String(navWidth));
    } catch {
      // ignore storage errors
    }
  }, [navWidth]);

  if (initialCategory !== prevInitialCategory) {
    setPrevInitialCategory(initialCategory);
    setActiveCategory(
      SETTINGS_CATEGORIES.some((c) => c.id === initialCategory) ? initialCategory : 'general'
    );
  }

  useEffect(() => {
    let isCurrent = true;
    desktopBridge
      .checkExternalTools()
      .then((res) => {
        if (isCurrent && res) {
          setToolsStatus(res);
        }
      })
      .catch((err) => {
        console.warn('Failed to check external tools:', err);
      });
    return () => {
      isCurrent = false;
    };
  }, []);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = 0;
    }
  }, [activeCategory]);

  useEffect(() => {
    if (shortcutSubDialogOpen) return;
    const handleKeyDown = (e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (document.activeElement && typeof document.activeElement.blur === 'function') {
          document.activeElement.blur();
        }
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [onClose, shortcutSubDialogOpen]);

  const toolsFoundCount = useMemo(() => {
    if (!toolsStatus) return null;
    const tools = ['mkvmerge', 'mkvextract', 'mkvpropedit', 'ffmpeg', 'ffsubsync', 'mpv'];
    return tools.filter((t) => toolsStatus[t]?.found).length;
  }, [toolsStatus]);

  const handleSelectCategory = (catId) => {
    setActiveCategory(catId);
    onCategoryChange?.(catId);
  };

  const handlePickDefaultOutputDir = async () => {
    try {
      const chosen = await desktopBridge.pickFolder(settings.default_output_dir);
      if (chosen) {
        onChange({ ...settings, default_output_dir: chosen });
      }
    } catch (err) {
      console.error('Failed to pick default output folder', err);
    }
  };

  const handleClearDefaultOutputDir = () => {
    onChange({ ...settings, default_output_dir: '' });
  };

  const currentThemeMode = settings.theme_mode || 'dark';
  const currentCatMeta =
    SETTINGS_CATEGORIES.find((c) => c.id === activeCategory) || SETTINGS_CATEGORIES[0];

  const surfaceSx = (theme) => ({
    borderRadius: 2,
    border: '1px solid',
    borderColor: 'divider',
    bgcolor: theme.palette.mode === 'light' ? '#FAFAFC' : '#111622',
    overflow: 'hidden',
  });

  return (
    <Box
      data-testid="settings-view"
      role="region"
      aria-label="Settings"
      sx={{
        flex: 1,
        minHeight: 0,
        display: 'flex',
        flexDirection: 'column',
        overflow: 'hidden',
      }}
    >
      {/* Top Settings Header */}
      <Box
        sx={(theme) => ({
          px: { xs: 2.5, md: 4 },
          py: 2,
          borderBottom: '1px solid',
          borderColor: 'divider',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 2,
          flexShrink: 0,
          bgcolor: theme.palette.mode === 'light' ? '#FAFAFC' : '#0B0F18',
        })}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5, minWidth: 0 }}>
          <Button
            variant="outlined"
            size="small"
            startIcon={<ArrowBack fontSize="small" />}
            onClick={onClose}
            aria-label="Back to workspace"
            sx={{
              height: 36,
              px: 1.5,
              borderRadius: 1.5,
              fontWeight: 600,
              flexShrink: 0,
            }}
          >
            Back
          </Button>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.25, minWidth: 0 }}>
            <Box
              sx={(theme) => ({
                display: { xs: 'none', sm: 'flex' },
                alignItems: 'center',
                justifyContent: 'center',
                width: 34,
                height: 34,
                borderRadius: 1.75,
                bgcolor: theme.palette.mode === 'light' ? '#E8ECF2' : 'rgba(148, 163, 184, 0.08)',
                border: '1px solid',
                borderColor: 'divider',
                color: 'text.secondary',
                flexShrink: 0,
              })}
            >
              <Settings sx={{ fontSize: 18 }} />
            </Box>
            <Box sx={{ minWidth: 0 }}>
              <Typography variant="h6" fontWeight={600} sx={{ fontSize: '1.05rem', lineHeight: 1.2 }}>
                Settings
              </Typography>
              <Typography variant="caption" color="text.secondary" sx={{ fontSize: '0.74rem' }} noWrap>
                {currentCatMeta.description}
              </Typography>
            </Box>
          </Box>
        </Box>

        <Box sx={{ display: { xs: 'none', sm: 'flex' }, alignItems: 'center', gap: 0.75, flexShrink: 0 }}>
          <Box
            component="kbd"
            sx={(theme) => ({
              px: 0.75,
              py: 0.2,
              borderRadius: 1,
              border: '1px solid',
              borderColor: 'divider',
              bgcolor: theme.palette.mode === 'light' ? '#E8ECF2' : '#111827',
              fontFamily: 'monospace',
              fontSize: '0.68rem',
              color: 'text.secondary',
            })}
          >
            Esc
          </Box>
          <Typography variant="caption" sx={{ color: 'text.secondary', fontSize: '0.72rem' }}>
            to return
          </Typography>
        </Box>
      </Box>

      {/* Two-Pane Body */}
      <Box
        ref={bodyRef}
        sx={{
          flex: 1,
          minHeight: 0,
          display: 'flex',
          flexDirection: { xs: 'column', md: 'row' },
          overflow: 'hidden',
          userSelect: isResizingNav ? 'none' : 'auto',
        }}
      >
        {/* Left Category Navigation */}
        <Box
          role="tablist"
          aria-label="Settings categories"
          sx={(theme) => ({
            width: { xs: '100%', md: navWidth },
            flexShrink: 0,
            borderBottom: { xs: '1px solid', md: 'none' },
            borderColor: 'divider',
            bgcolor: theme.palette.mode === 'light' ? '#F4F6F9' : '#0B0F18',
            p: { xs: 1.25, md: 2 },
            display: 'flex',
            flexDirection: { xs: 'row', md: 'column' },
            gap: 0.75,
            overflowX: { xs: 'auto', md: 'visible' },
            overflowY: { xs: 'hidden', md: 'auto' },
          })}
        >
          {SETTINGS_CATEGORIES.map((cat) => {
            const selected = activeCategory === cat.id;
            const IconComp = cat.icon;
            return (
              <Button
                key={cat.id}
                role="tab"
                aria-selected={selected}
                onClick={() => handleSelectCategory(cat.id)}
                startIcon={<IconComp fontSize="small" />}
                sx={(theme) => ({
                  justifyContent: { xs: 'center', md: 'flex-start' },
                  textAlign: 'left',
                  px: 1.5,
                  py: 1,
                  minHeight: 40,
                  borderRadius: 1.75,
                  fontSize: '0.82rem',
                  fontWeight: selected ? 600 : 500,
                  whiteSpace: 'nowrap',
                  flexShrink: 0,
                  color: selected ? 'text.primary' : 'text.secondary',
                  bgcolor: selected
                    ? theme.palette.mode === 'light'
                      ? '#FAFAFC'
                      : 'rgba(99, 102, 241, 0.14)'
                    : 'transparent',
                  border: '1px solid',
                  borderColor: selected
                    ? theme.palette.mode === 'light'
                      ? 'rgba(15, 23, 42, 0.12)'
                      : 'rgba(129, 140, 248, 0.35)'
                    : 'transparent',
                  '&:hover': {
                    bgcolor: selected
                      ? theme.palette.mode === 'light'
                        ? '#FAFAFC'
                        : 'rgba(99, 102, 241, 0.18)'
                      : theme.palette.mode === 'light'
                      ? 'rgba(15, 23, 42, 0.04)'
                      : 'rgba(148, 163, 184, 0.08)',
                    color: 'text.primary',
                  },
                })}
              >
                {cat.label}
              </Button>
            );
          })}
        </Box>

        {/* Draggable Settings Category Resize Handle */}
        <Box
          role="separator"
          aria-label="Resize settings categories"
          aria-orientation="vertical"
          onMouseDown={(e) => {
            e.preventDefault();
            try {
              window.getSelection()?.removeAllRanges();
            } catch {}
            resizingNavRef.current = true;
            setIsResizingNav(true);
            document.body.style.cursor = 'col-resize';
            document.body.style.userSelect = 'none';
            document.body.style.webkitUserSelect = 'none';
            document.documentElement.style.cursor = 'col-resize';
            document.documentElement.style.userSelect = 'none';
            document.documentElement.style.webkitUserSelect = 'none';
          }}
          sx={{
            display: { xs: 'none', md: 'block' },
            width: 4,
            flexShrink: 0,
            cursor: 'col-resize',
            bgcolor: isResizingNav ? 'primary.main' : 'divider',
            transition: isResizingNav ? 'none' : 'background-color 0.15s ease',
            '&:hover': { bgcolor: 'primary.main' },
            zIndex: 10,
          }}
        />

        {/* Right Category Content Panel */}
        <Box
          ref={scrollRef}
          role="tabpanel"
          aria-label={currentCatMeta.label}
          data-testid="settings-scroll-container"
          sx={{
            flex: 1,
            minHeight: 0,
            overflowY: 'auto',
            px: { xs: 2.5, md: 4 },
            py: 3,
          }}
        >
          <Box sx={{ maxWidth: 740, display: 'flex', flexDirection: 'column', gap: 3.5 }}>
            {activeCategory === 'general' && (
              <>
                <Box>
                  <CategorySectionHeader
                    title="Appearance & Theme"
                    subtitle="Choose between Carbon-Slate Dark, Anodized Slate Light, or follow OS preference."
                  />
                  <Box sx={surfaceSx}>
                    <Box sx={{ p: 2, display: 'flex', flexDirection: 'column', gap: 1.25 }}>
                      <Box
                        data-testid="theme-selector"
                        role="group"
                        aria-label="Theme mode"
                        sx={(theme) => ({
                          display: 'grid',
                          gridTemplateColumns: '1fr 1fr 1fr',
                          gap: 1,
                          p: 0.5,
                          borderRadius: 2,
                          bgcolor: theme.palette.mode === 'light' ? '#E8ECF2' : '#0B0F18',
                          border: '1px solid',
                          borderColor: 'divider',
                        })}
                      >
                        {[
                          { id: 'dark', label: 'Dark', icon: DarkModeOutlined },
                          { id: 'light', label: 'Light', icon: LightModeOutlined },
                          { id: 'system', label: 'System', icon: SettingsBrightnessOutlined },
                        ].map((opt) => {
                          const selected = currentThemeMode === opt.id;
                          const IconComp = opt.icon;
                          return (
                            <Button
                              key={opt.id}
                              size="small"
                              data-testid={`theme-mode-${opt.id}`}
                              aria-pressed={selected}
                              startIcon={<IconComp fontSize="small" />}
                              onClick={() => onChange({ ...settings, theme_mode: opt.id })}
                              sx={{
                                borderRadius: 1.5,
                                height: 36,
                                fontSize: '0.80rem',
                                fontWeight: 600,
                                color: selected ? 'text.primary' : 'text.secondary',
                                bgcolor: selected ? 'rgba(148, 163, 184, 0.14)' : 'transparent',
                                border: '1px solid',
                                borderColor: selected ? 'rgba(148, 163, 184, 0.24)' : 'transparent',
                                '&:hover': {
                                  bgcolor: selected
                                    ? 'rgba(148, 163, 184, 0.18)'
                                    : 'rgba(148, 163, 184, 0.06)',
                                  color: 'text.primary',
                                },
                              }}
                            >
                              {opt.label}
                            </Button>
                          );
                        })}
                      </Box>
                      <Typography variant="caption" sx={{ color: 'text.secondary', fontSize: '0.73rem' }}>
                        {currentThemeMode === 'system'
                          ? `Currently following OS preference (${prefersDark ? 'Dark' : 'Light'}).`
                          : 'The live CLI console stays dark for optimal ANSI readability.'}
                      </Typography>
                    </Box>
                  </Box>
                </Box>

                <Divider />

                <Box>
                  <CategorySectionHeader
                    title="Default Output Directory"
                    subtitle="Leave blank to place processed files alongside the source media."
                  />
                  <Box sx={surfaceSx}>
                    <Box sx={{ p: 2 }}>
                      <Box sx={{ display: 'flex', gap: 1.25, alignItems: 'flex-start' }}>
                        <TextField
                          size="small"
                          fullWidth
                          label="Default Output Folder"
                          value={settings.default_output_dir || ''}
                          placeholder="Defaults to source folder if empty"
                          onChange={(e) =>
                            onChange({ ...settings, default_output_dir: e.target.value })
                          }
                          helperText={
                            settings.default_output_dir
                              ? 'All processed files will default to this folder'
                              : 'If not configured, output files default to the source video folder'
                          }
                          slotProps={{
                            input: {
                              endAdornment: settings.default_output_dir ? (
                                <InputAdornment position="end">
                                  <Tooltip title="Clear default output folder" arrow>
                                    <IconButton
                                      size="small"
                                      aria-label="Clear default output folder"
                                      onClick={handleClearDefaultOutputDir}
                                      edge="end"
                                      sx={{ p: 0.5, color: 'text.secondary' }}
                                    >
                                      <ClearIcon sx={{ fontSize: 16 }} />
                                    </IconButton>
                                  </Tooltip>
                                </InputAdornment>
                              ) : null,
                            },
                          }}
                          sx={{
                            '& .MuiOutlinedInput-root': { height: 40 },
                            '& .MuiFormHelperText-root': { fontSize: '0.72rem' },
                          }}
                        />
                        <Button
                          variant="outlined"
                          size="small"
                          startIcon={<FolderOpenOutlined fontSize="small" />}
                          onClick={handlePickDefaultOutputDir}
                          sx={{ flexShrink: 0, height: 40, px: 2.25, fontWeight: 600, borderRadius: 1.5 }}
                        >
                          Browse
                        </Button>
                      </Box>
                    </Box>
                  </Box>
                </Box>

                <Divider />

                <Box>
                  <CategorySectionHeader
                    title="Notifications & Feedback"
                    subtitle="Configure completion alerts and audio feedback."
                  />
                  <Box sx={surfaceSx}>
                    <SettingToggleRow
                      icon={NotificationsActiveOutlined}
                      title="Notify when task finishes"
                      description="Displays a desktop notification when processing completes"
                      checked={settings.notify_on_finish ?? true}
                      onChange={(val) => onChange({ ...settings, notify_on_finish: val })}
                      divider
                    />
                    <SettingToggleRow
                      title="Play sound on completion"
                      description="Plays a gentle chime on success or alert sound on error"
                      checked={settings.sound_on_finish ?? true}
                      onChange={(val) => onChange({ ...settings, sound_on_finish: val })}
                    />
                  </Box>
                </Box>
              </>
            )}

            {activeCategory === 'audio_subtitles' && (
              <>
                <Box>
                  <CategorySectionHeader
                    title="Audio & Transcoding"
                    subtitle="Configure Opus re-encoding and automatic waveform audio alignment."
                  />
                  <Box sx={surfaceSx}>
                    <Box
                      sx={{
                        p: 2,
                        display: 'flex',
                        flexDirection: 'column',
                        gap: 2,
                        borderBottom: '1px solid',
                        borderColor: 'divider',
                      }}
                    >
                      <TextField
                        select
                        size="small"
                        fullWidth
                        label="Opus Audio Encoding"
                        value={settings.opus_mode || 'off'}
                        onChange={(e) => onChange({ ...settings, opus_mode: e.target.value })}
                        helperText="Re-encode kept and merged audio tracks to Opus to save space (applied to audio muxing modes)"
                        sx={{
                          '& .MuiOutlinedInput-root': { height: 40 },
                          '& .MuiFormHelperText-root': { color: 'text.secondary', fontSize: '0.72rem' },
                        }}
                      >
                        <MenuItem value="off">Disabled (Keep original audio lossless)</MenuItem>
                        <MenuItem value="prompt">Ask per batch (Interactive prompt with preview)</MenuItem>
                        <MenuItem value="always">Always convert to Opus</MenuItem>
                      </TextField>

                      <Box
                        sx={{
                          display: 'grid',
                          gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr' },
                          gap: 1.75,
                          alignItems: 'flex-start',
                        }}
                      >
                        <TextField
                          type="number"
                          size="small"
                          fullWidth
                          label="Opus Bitrate (kbps)"
                          value={settings.opus_bitrate ?? 128}
                          onChange={(e) => {
                            const val = Math.max(32, Math.min(512, Number(e.target.value) || 128));
                            onChange({ ...settings, opus_bitrate: val });
                          }}
                          inputProps={{ min: 32, max: 512, step: 16 }}
                          helperText="e.g. 128k for stereo, 192k–320k for 5.1 surround"
                          disabled={settings.opus_mode === 'off'}
                          sx={{
                            '& .MuiOutlinedInput-root': { height: 40 },
                            '& .MuiFormHelperText-root': { color: 'text.secondary', fontSize: '0.72rem' },
                          }}
                        />

                        <Box
                          sx={(theme) => ({
                            border: '1px solid',
                            borderColor: 'divider',
                            borderRadius: 1.5,
                            px: 1.5,
                            py: 1,
                            bgcolor: theme.palette.mode === 'light' ? '#F4F6F9' : '#0B0F18',
                            display: 'flex',
                            alignItems: 'center',
                            minHeight: 40,
                            opacity: settings.opus_mode === 'off' ? 0.6 : 1,
                          })}
                        >
                          <FormControlLabel
                            disabled={settings.opus_mode === 'off'}
                            control={
                              <Checkbox
                                size="small"
                                checked={settings.opus_downmix !== false}
                                onChange={(e) =>
                                  onChange({ ...settings, opus_downmix: e.target.checked })
                                }
                                disabled={settings.opus_mode === 'off'}
                              />
                            }
                            label={
                              <Box sx={{ display: 'flex', flexDirection: 'column', userSelect: 'none' }}>
                                <Typography sx={{ fontSize: '0.82rem', fontWeight: 600 }}>
                                  Downmix to stereo (2.0)
                                </Typography>
                                <Typography
                                  variant="caption"
                                  sx={{ color: 'text.secondary', fontSize: '0.70rem', lineHeight: 1.25 }}
                                >
                                  Uncheck to preserve original channels (e.g. 5.1 / 7.1)
                                </Typography>
                              </Box>
                            }
                            sx={{ width: '100%', m: 0 }}
                          />
                        </Box>
                      </Box>
                    </Box>

                    <SettingToggleRow
                      title="Auto-sync Audio"
                      description="Waveform cross-correlation delay calculation (applied when merging audio)"
                      checked={settings.auto_audio ?? true}
                      onChange={(val) => onChange({ ...settings, auto_audio: val })}
                    />
                  </Box>
                </Box>

                <Divider />

                <Box>
                  <CategorySectionHeader
                    title="Subtitles & Synchronization"
                    subtitle="Control ffsubsync speech alignment, max offset limits, and mpv auditioning."
                  />
                  <Box sx={surfaceSx}>
                    <SettingToggleRow
                      title="Auto-sync Subs"
                      description="Align subtitles to audio speech with FFsubsync (applied to subtitle modes)"
                      checked={settings.auto_subs ?? true}
                      onChange={(val) => onChange({ ...settings, auto_subs: val })}
                      divider
                    />

                    <SettingToggleRow
                      title="Enable Max Offset limit"
                      description="Cap maximum alignment search window in seconds (applied to subtitle modes)"
                      checked={settings.enable_max_offset}
                      onChange={(val) => onChange({ ...settings, enable_max_offset: val })}
                    />

                    <Box
                      sx={{
                        px: 2,
                        pb: 2,
                        pt: 0.5,
                        borderBottom: '1px solid',
                        borderColor: 'divider',
                      }}
                    >
                      <TextField
                        label="FFsubsync Max Offset (seconds)"
                        type="number"
                        size="small"
                        fullWidth
                        disabled={!settings.enable_max_offset}
                        value={settings.max_offset}
                        onChange={(e) => onChange({ ...settings, max_offset: e.target.value })}
                        helperText="Restricts ffsubsync alignment search to this maximum number of seconds"
                        sx={{
                          '& .MuiOutlinedInput-root': { height: 40 },
                          '& .MuiFormHelperText-root': { fontSize: '0.72rem' },
                        }}
                      />
                    </Box>

                    <SettingToggleRow
                      icon={PlayArrow}
                      title="Preview sync with mpv before muxing"
                      description="Open an interactive verification dialog after delay calculation to audition and nudge audio/subtitle offsets in mpv before final remuxing"
                      checked={settings.preview_mpv}
                      onChange={(val) => onChange({ ...settings, preview_mpv: val })}
                    />
                  </Box>
                </Box>
              </>
            )}

            {activeCategory === 'integrations' && (
              <Box data-testid="opensubtitles-settings-card">
                <CategorySectionHeader
                  title="OpenSubtitles.com API Integration"
                  subtitle="Required for searching and downloading missing subtitles directly via syncforge-cli. Stored in shared user configuration (~/.config/syncforge/config.json)."
                  action={
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexShrink: 0 }}>
                      {settings.opensubtitles_api_key ? (
                        <Chip
                          size="small"
                          icon={<CheckCircleOutlined sx={{ fontSize: '13px !important' }} />}
                          label="Configured"
                          color="success"
                          variant="outlined"
                          sx={{ height: 22, fontSize: '0.68rem', fontWeight: 600 }}
                        />
                      ) : (
                        <Chip
                          size="small"
                          label="Optional"
                          variant="outlined"
                          sx={{ height: 22, fontSize: '0.68rem', fontWeight: 600, color: 'text.secondary' }}
                        />
                      )}
                      <Button
                        size="small"
                        variant="text"
                        component="a"
                        href="https://www.opensubtitles.com/en/consumers"
                        target="_blank"
                        rel="noreferrer"
                        endIcon={<OpenInNewOutlined sx={{ fontSize: 13 }} />}
                        sx={{ fontSize: '0.74rem', textTransform: 'none', py: 0.25, px: 0.75 }}
                      >
                        Get Free API Key
                      </Button>
                    </Box>
                  }
                />
                <Box sx={surfaceSx}>
                  <Box sx={{ p: 2.25, display: 'flex', flexDirection: 'column', gap: 2 }}>
                    <SecretInputField
                      label="OpenSubtitles API Key"
                      testId="opensubtitles-api-key-input"
                      value={settings.opensubtitles_api_key || ''}
                      placeholder="Enter your OpenSubtitles API Consumer Key"
                      visible={showApiKey}
                      onToggleVisible={() => setShowApiKey((v) => !v)}
                      onChange={(val) => onChange({ ...settings, opensubtitles_api_key: val })}
                      onClear={() => onChange({ ...settings, opensubtitles_api_key: '' })}
                      toggleAriaLabel={showApiKey ? 'Hide API key' : 'Show API key'}
                      clearAriaLabel="Clear API key"
                      clearTooltip="Clear OpenSubtitles API Key"
                      helperText={
                        settings.opensubtitles_api_key
                          ? 'Stored in shared user configuration (~/.config/syncforge/config.json)'
                          : 'Leave empty if you do not use online subtitle search tools'
                      }
                    />

                    <SecretInputField
                      label="OpenSubtitles User Token (Optional VIP / JWT)"
                      value={settings.opensubtitles_token || ''}
                      placeholder="Optional User VIP / Bearer Token"
                      visible={showApiToken}
                      onToggleVisible={() => setShowApiToken((v) => !v)}
                      onChange={(val) => onChange({ ...settings, opensubtitles_token: val })}
                      onClear={() => onChange({ ...settings, opensubtitles_token: '' })}
                      toggleAriaLabel={showApiToken ? 'Hide token' : 'Show token'}
                      clearAriaLabel="Clear user token"
                      clearTooltip="Clear User Token"
                      helperText="Optional: increases daily download quotas for registered or VIP accounts"
                    />
                  </Box>
                </Box>
              </Box>
            )}

            {activeCategory === 'shortcuts' && (
              <ShortcutsCategoryPanel
                shortcuts={shortcuts}
                onShortcutsChange={onShortcutsChange}
                onSubDialogChange={setShortcutSubDialogOpen}
              />
            )}

            {activeCategory === 'updates' && (
              <>
                <Box>
                  <CategorySectionHeader
                    title="Portable Mode & External Tools"
                    subtitle="Live detection of external CLI binaries in PATH or local tools/ and bin/ directories."
                    action={
                      toolsFoundCount !== null && (
                        <Chip
                          size="small"
                          label={`${toolsFoundCount}/6 Ready`}
                          variant="outlined"
                          sx={{ height: 22, fontSize: '0.68rem', fontWeight: 600 }}
                        />
                      )
                    }
                  />
                  <Box sx={surfaceSx}>
                    <Box sx={{ p: 2, display: 'flex', flexDirection: 'column', gap: 1.25 }}>
                      <Box sx={{ display: 'flex', gap: 0.75, flexWrap: 'wrap' }}>
                        {['mkvmerge', 'mkvextract', 'mkvpropedit', 'ffmpeg', 'ffsubsync', 'mpv'].map(
                          (tool) => {
                            const info = toolsStatus ? toolsStatus[tool] : null;
                            const isGreen = info ? info.found === true : false;
                            const isRed = info ? info.found === false : false;

                            const tooltipText = isGreen
                              ? info.path
                                ? `Found: ${info.path}`
                                : `${tool} detected in PATH or application directory`
                              : isRed
                              ? `${tool} not found in PATH or application directory`
                              : `Checking ${tool}...`;

                            return (
                              <Tooltip key={tool} title={tooltipText} arrow>
                                <Box
                                  component="span"
                                  data-testid={`tool-status-${tool}`}
                                  data-status={isGreen ? 'found' : isRed ? 'missing' : 'checking'}
                                  sx={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    gap: 0.6,
                                    px: 1,
                                    py: 0.35,
                                    borderRadius: 1.25,
                                    bgcolor: isGreen
                                      ? 'rgba(34, 197, 94, 0.12)'
                                      : isRed
                                      ? 'rgba(239, 68, 68, 0.12)'
                                      : 'action.hover',
                                    border: '1px solid',
                                    borderColor: isGreen
                                      ? 'rgba(34, 197, 94, 0.38)'
                                      : isRed
                                      ? 'rgba(239, 68, 68, 0.38)'
                                      : 'divider',
                                    fontFamily: 'monospace',
                                    fontSize: '0.72rem',
                                    fontWeight: 600,
                                    color: isGreen
                                      ? '#4ADE80'
                                      : isRed
                                      ? '#F87171'
                                      : 'text.secondary',
                                    cursor: 'default',
                                  }}
                                >
                                  <Box
                                    component="span"
                                    sx={{
                                      width: 6,
                                      height: 6,
                                      borderRadius: '50%',
                                      bgcolor: isGreen
                                        ? '#22C55E'
                                        : isRed
                                        ? '#EF4444'
                                        : 'text.disabled',
                                      flexShrink: 0,
                                    }}
                                  />
                                  {tool}
                                </Box>
                              </Tooltip>
                            );
                          }
                        )}
                      </Box>
                      <Typography sx={{ fontSize: '0.73rem', color: 'text.secondary', lineHeight: 1.5 }}>
                        SyncForge automatically detects MKVToolNix (<code>mkvmerge</code>,{' '}
                        <code>mkvextract</code>, <code>mkvpropedit</code>), FFmpeg (
                        <code>ffmpeg</code>), ffsubsync (<code>ffsubsync</code>), and mpv (
                        <code>mpv</code>). You can install them system-wide or place their
                        executables directly in the application folder (or a <code>tools/</code> or{' '}
                        <code>bin/</code> subfolder) for full portability.
                      </Typography>
                    </Box>
                  </Box>
                </Box>

                {updater && (
                  <>
                    <Divider />
                    <Box data-testid="update-settings">
                      <CategorySectionHeader
                        title="Application Updates"
                        subtitle="Manage automatic background downloads and install verified releases."
                      />
                      <Box sx={surfaceSx}>
                        {updater.info?.supported && (
                          <SettingToggleRow
                            title="Automatically download updates"
                            description="Check at startup and every four hours. You choose when to restart and install."
                            checked={settings.auto_update !== false}
                            onChange={(checked) => onChange({ ...settings, auto_update: checked })}
                            divider
                          />
                        )}
                        <UpdateSettings updater={updater} running={running} />
                      </Box>
                    </Box>
                  </>
                )}
              </>
            )}
          </Box>
        </Box>
      </Box>
    </Box>
  );
}
