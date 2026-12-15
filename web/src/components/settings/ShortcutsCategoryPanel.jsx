import { useEffect, useMemo, useState } from 'react';
import {
  Box,
  Button,
  Chip,
  Collapse,
  Dialog,
  IconButton,
  InputAdornment,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import ClearIcon from '@mui/icons-material/Clear';
import EditOutlined from '@mui/icons-material/EditOutlined';
import InfoOutlined from '@mui/icons-material/InfoOutlined';
import KeyboardArrowDown from '@mui/icons-material/KeyboardArrowDown';
import KeyboardOutlined from '@mui/icons-material/KeyboardOutlined';
import RestartAlt from '@mui/icons-material/RestartAlt';
import SearchOutlined from '@mui/icons-material/SearchOutlined';
import UnfoldLessOutlined from '@mui/icons-material/UnfoldLessOutlined';
import UnfoldMoreOutlined from '@mui/icons-material/UnfoldMoreOutlined';
import WarningAmberRounded from '@mui/icons-material/WarningAmberRounded';
import {
  ALL_SHORTCUT_ITEMS,
  DEFAULT_SHORTCUTS,
  SHORTCUT_GROUPS,
  formatEventToShortcut,
  formatShortcutDisplay,
  splitShortcutKeys,
} from '../../shortcuts';

export default function ShortcutsCategoryPanel({
  shortcuts = DEFAULT_SHORTCUTS,
  onShortcutsChange,
  onSubDialogChange,
}) {
  const [editingShortcut, setEditingShortcut] = useState(null);
  const [conflictState, setConflictState] = useState(null);
  const [shortcutFilter, setShortcutFilter] = useState('');
  const [expandedShortcutGroups, setExpandedShortcutGroups] = useState({
    'Task Execution & Merging': true,
    'Workspace & Diagnostics': true,
    'Quick Module Switching': true,
  });

  useEffect(() => {
    onSubDialogChange?.(Boolean(editingShortcut || conflictState));
  }, [editingShortcut, conflictState, onSubDialogChange]);

  const updateShortcuts = (next) => {
    onShortcutsChange?.(next);
  };

  useEffect(() => {
    if (!editingShortcut || conflictState) return;
    const handleCaptureKeyDown = (e) => {
      const combo = formatEventToShortcut(e);
      if (!combo) return;
      e.preventDefault();
      e.stopPropagation();

      const conflictingItem = ALL_SHORTCUT_ITEMS.find(
        (item) =>
          item.id !== editingShortcut.id &&
          (shortcuts[item.id] || '').toLowerCase() === combo.toLowerCase()
      );

      if (conflictingItem) {
        setConflictState({
          targetId: editingShortcut.id,
          targetLabel: editingShortcut.label,
          conflictingId: conflictingItem.id,
          conflictingLabel: conflictingItem.label,
          combo,
        });
      } else {
        onShortcutsChange?.({
          ...shortcuts,
          [editingShortcut.id]: combo,
        });
        setEditingShortcut(null);
      }
    };
    window.addEventListener('keydown', handleCaptureKeyDown, true);
    return () => window.removeEventListener('keydown', handleCaptureKeyDown, true);
  }, [editingShortcut, conflictState, shortcuts, onShortcutsChange]);

  const toggleShortcutGroup = (cat) => {
    setExpandedShortcutGroups((prev) => ({
      ...prev,
      [cat]: prev[cat] === undefined ? false : !prev[cat],
    }));
  };

  const allShortcutsExpanded = useMemo(() => {
    return Object.values(expandedShortcutGroups).every(Boolean);
  }, [expandedShortcutGroups]);

  const toggleAllShortcuts = () => {
    const nextVal = !allShortcutsExpanded;
    const next = {};
    SHORTCUT_GROUPS.forEach((g) => {
      next[g.category] = nextVal;
    });
    setExpandedShortcutGroups(next);
  };

  const handleResetSingleShortcut = (item) => {
    const defaultCombo = DEFAULT_SHORTCUTS[item.id];
    const conflictingItem = ALL_SHORTCUT_ITEMS.find(
      (other) =>
        other.id !== item.id &&
        (shortcuts[other.id] || '').toLowerCase() === defaultCombo.toLowerCase()
    );
    if (conflictingItem) {
      setConflictState({
        targetId: item.id,
        targetLabel: item.label,
        conflictingId: conflictingItem.id,
        conflictingLabel: conflictingItem.label,
        combo: defaultCombo,
      });
    } else {
      updateShortcuts({
        ...shortcuts,
        [item.id]: defaultCombo,
      });
    }
  };

  const handleResetAllShortcuts = () => {
    updateShortcuts({ ...DEFAULT_SHORTCUTS });
    setEditingShortcut(null);
    setConflictState(null);
  };

  const modifiedCount = ALL_SHORTCUT_ITEMS.filter(
    (item) => (shortcuts[item.id] ?? DEFAULT_SHORTCUTS[item.id]) !== DEFAULT_SHORTCUTS[item.id]
  ).length;

  const filteredShortcutGroups = useMemo(() => {
    const q = shortcutFilter.trim().toLowerCase();
    if (!q) return SHORTCUT_GROUPS;

    return SHORTCUT_GROUPS.map((group) => {
      const matchedItems = group.items.filter((item) => {
        const combo = (shortcuts[item.id] ?? DEFAULT_SHORTCUTS[item.id] ?? '').toLowerCase();
        return (
          item.label.toLowerCase().includes(q) ||
          combo.includes(q) ||
          group.category.toLowerCase().includes(q)
        );
      });
      return {
        ...group,
        items: matchedItems,
      };
    }).filter((group) => group.items.length > 0);
  }, [shortcutFilter, shortcuts]);

  return (
    <>
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }} data-testid="shortcuts-page">
        {/* Shortcuts Toolbar & Search */}
        <Box
          sx={(theme) => ({
            flexShrink: 0,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 1.5,
            p: 1.5,
            borderRadius: 2.5,
            bgcolor: theme.palette.mode === 'light' ? '#FFFFFF' : '#111622',
            border: '1px solid',
            borderColor: 'divider',
          })}
        >
          <TextField
            size="small"
            placeholder="Filter shortcuts..."
            value={shortcutFilter}
            onChange={(e) => setShortcutFilter(e.target.value)}
            slotProps={{
              input: {
                startAdornment: (
                  <InputAdornment position="start">
                    <SearchOutlined sx={{ fontSize: 18, color: 'text.secondary' }} />
                  </InputAdornment>
                ),
                endAdornment: shortcutFilter ? (
                  <InputAdornment position="end">
                    <IconButton
                      size="small"
                      aria-label="Clear filter"
                      onClick={() => setShortcutFilter('')}
                      edge="end"
                      sx={{ p: 0.5 }}
                    >
                      <ClearIcon sx={{ fontSize: 15 }} />
                    </IconButton>
                  </InputAdornment>
                ) : null,
              },
            }}
            sx={{
              flex: 1,
              minWidth: 200,
              maxWidth: 320,
              '& .MuiOutlinedInput-root': {
                fontSize: '0.78rem',
                height: 40,
              },
            }}
          />

          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            {modifiedCount > 0 && (
              <Chip
                size="small"
                label={`${modifiedCount} customized`}
                sx={{
                  height: 22,
                  fontSize: '0.70rem',
                  fontWeight: 600,
                  bgcolor: 'rgba(245, 158, 11, 0.16)',
                  color: 'warning.main',
                  border: '1px solid rgba(245, 158, 11, 0.35)',
                }}
              />
            )}
            <Button
              size="small"
              variant="text"
              onClick={toggleAllShortcuts}
              startIcon={
                allShortcutsExpanded ? (
                  <UnfoldLessOutlined sx={{ fontSize: 14 }} />
                ) : (
                  <UnfoldMoreOutlined sx={{ fontSize: 14 }} />
                )
              }
              sx={{
                fontSize: '0.74rem',
                height: 40,
                px: 1.25,
                color: 'primary.light',
                textTransform: 'none',
                fontWeight: 600,
                flexShrink: 0,
              }}
            >
              {allShortcutsExpanded ? 'Collapse All' : 'Expand All'}
            </Button>
            <Button
              size="small"
              variant="outlined"
              aria-label="Reset all shortcuts"
              disabled={modifiedCount === 0}
              startIcon={<RestartAlt fontSize="small" />}
              onClick={handleResetAllShortcuts}
              sx={{
                fontSize: '0.74rem',
                height: 40,
                px: 1.5,
                fontWeight: 600,
                flexShrink: 0,
              }}
            >
              Reset All
            </Button>
          </Box>
        </Box>

        {filteredShortcutGroups.length === 0 ? (
          <Box
            sx={{
              p: 4,
              textAlign: 'center',
              borderRadius: 2,
              border: '1px dashed',
              borderColor: 'divider',
            }}
          >
            <Typography variant="body2" color="text.secondary">
              No shortcuts matched &ldquo;{shortcutFilter}&rdquo;
            </Typography>
          </Box>
        ) : (
          filteredShortcutGroups.map((group) => (
            <Box
              key={group.category}
              sx={(theme) => ({
                flexShrink: 0,
                borderRadius: 2.5,
                border: '1px solid',
                borderColor: 'divider',
                bgcolor: theme.palette.mode === 'light' ? '#FFFFFF' : '#111622',
                overflow: 'hidden',
              })}
            >
              <Box
                role="button"
                tabIndex={0}
                aria-expanded={expandedShortcutGroups[group.category] !== false}
                onClick={() => toggleShortcutGroup(group.category)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    toggleShortcutGroup(group.category);
                  }
                }}
                sx={(theme) => ({
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  px: 2,
                  py: 1.15,
                  cursor: 'pointer',
                  userSelect: 'none',
                  borderBottom:
                    expandedShortcutGroups[group.category] !== false ? '1px solid' : 'none',
                  borderColor: 'divider',
                  bgcolor: theme.palette.mode === 'light' ? '#F4F6F9' : '#0B0F18',
                  transition: 'background-color 0.15s ease',
                  '&:hover': {
                    bgcolor: theme.palette.mode === 'light' ? '#ECEFF4' : '#0E1320',
                  },
                })}
              >
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.25 }}>
                  <KeyboardOutlined sx={{ color: group.color, fontSize: 17 }} />
                  <Typography
                    variant="subtitle2"
                    fontWeight={600}
                    sx={{
                      color: group.color,
                      fontSize: '0.80rem',
                    }}
                  >
                    {group.category}
                  </Typography>
                </Box>

                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                  <Chip
                    size="small"
                    label={`${group.items.length} shortcut${group.items.length === 1 ? '' : 's'}`}
                    sx={{
                      height: 20,
                      fontSize: '0.66rem',
                      fontWeight: 600,
                      bgcolor: 'action.hover',
                      color: 'text.secondary',
                      border: '1px solid',
                      borderColor: 'divider',
                    }}
                  />
                  <Box
                    aria-hidden="true"
                    sx={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      p: 0.25,
                      color: 'text.secondary',
                      transition: 'transform 0.2s cubic-bezier(0.4, 0, 0.2, 1)',
                      transform:
                        expandedShortcutGroups[group.category] !== false
                          ? 'rotate(180deg)'
                          : 'rotate(0deg)',
                    }}
                  >
                    <KeyboardArrowDown sx={{ fontSize: 18 }} />
                  </Box>
                </Box>
              </Box>

              <Collapse
                in={expandedShortcutGroups[group.category] !== false}
                timeout="auto"
                unmountOnExit={false}
              >
                <Box sx={{ display: 'flex', flexDirection: 'column' }}>
                  {group.items.map((item, index) => {
                    const combo = shortcuts[item.id] ?? DEFAULT_SHORTCUTS[item.id];
                    const isModified = combo !== DEFAULT_SHORTCUTS[item.id];
                    const keys = splitShortcutKeys(combo);
                    const isLast = index === group.items.length - 1;

                    return (
                      <Box
                        key={item.id}
                        role="button"
                        tabIndex={0}
                        aria-label={`Change shortcut for ${item.label}`}
                        data-testid={`shortcut-row-${item.id}`}
                        onClick={() => {
                          setConflictState(null);
                          setEditingShortcut(item);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' || e.key === ' ') {
                            e.preventDefault();
                            setConflictState(null);
                            setEditingShortcut(item);
                          }
                        }}
                        sx={(theme) => ({
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          py: 1,
                          px: 2,
                          cursor: 'pointer',
                          borderBottom: isLast ? 'none' : '1px solid',
                          borderColor: 'divider',
                          bgcolor: isModified ? 'rgba(245, 158, 11, 0.05)' : 'transparent',
                          transition: 'background-color 0.12s ease, border-color 0.12s ease',
                          '&:hover': {
                            bgcolor: isModified
                              ? 'rgba(245, 158, 11, 0.10)'
                              : theme.palette.mode === 'light'
                              ? 'rgba(99, 102, 241, 0.05)'
                              : 'rgba(99, 102, 241, 0.08)',
                          },
                        })}
                      >
                        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, minWidth: 0 }}>
                          <Typography
                            sx={{
                              fontSize: '0.83rem',
                              color: 'text.primary',
                              fontWeight: isModified ? 600 : 500,
                            }}
                          >
                            {item.label}
                          </Typography>
                          {isModified && (
                            <Tooltip
                              title={`Modified (Default: ${formatShortcutDisplay(
                                DEFAULT_SHORTCUTS[item.id]
                              )})`}
                              arrow
                            >
                              <Box
                                component="span"
                                data-testid={`shortcut-modified-${item.id}`}
                                sx={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 0.4,
                                  px: 0.75,
                                  py: 0.15,
                                  borderRadius: 1,
                                  bgcolor: 'rgba(245, 158, 11, 0.16)',
                                  border: '1px solid rgba(245, 158, 11, 0.35)',
                                  color: '#FBBF24',
                                  fontSize: '0.66rem',
                                  fontWeight: 600,
                                }}
                              >
                                <EditOutlined sx={{ fontSize: 12 }} />
                                Edited
                              </Box>
                            </Tooltip>
                          )}
                        </Box>

                        <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75 }}>
                          {keys.length > 0 ? (
                            <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}>
                              {keys.map((key, kIdx) => (
                                <Box
                                  component="kbd"
                                  key={kIdx}
                                  sx={(theme) => ({
                                    px: 1,
                                    py: 0.28,
                                    minWidth: 28,
                                    textAlign: 'center',
                                    fontFamily: 'monospace',
                                    fontSize: '0.74rem',
                                    fontWeight: 600,
                                    color: isModified
                                      ? '#FBBF24'
                                      : theme.palette.mode === 'light'
                                      ? '#0F172A'
                                      : '#E2E8F0',
                                    bgcolor:
                                      theme.palette.mode === 'light' ? '#F1F3F7' : '#161E2E',
                                    border: '1px solid',
                                    borderColor: isModified
                                      ? 'rgba(245, 158, 11, 0.45)'
                                      : 'divider',
                                    borderBottomWidth: '2px',
                                    borderRadius: 1,
                                    boxShadow:
                                      theme.palette.mode === 'light'
                                        ? '0 1px 2px rgba(15, 23, 42, 0.08)'
                                        : '0 1px 2px rgba(0,0,0,0.4)',
                                  })}
                                >
                                  {key}
                                </Box>
                              ))}
                            </Box>
                          ) : (
                            <Chip
                              size="small"
                              label="Unassigned"
                              sx={{
                                height: 22,
                                fontSize: '0.70rem',
                                fontFamily: 'monospace',
                                bgcolor: 'rgba(239, 68, 68, 0.12)',
                                color: '#F87171',
                                border: '1px solid rgba(239, 68, 68, 0.3)',
                              }}
                            />
                          )}

                          {isModified && (
                            <Tooltip
                              title={`Reset to default (${DEFAULT_SHORTCUTS[item.id]})`}
                              arrow
                            >
                              <IconButton
                                size="small"
                                aria-label={`Reset shortcut for ${item.label}`}
                                data-testid={`reset-shortcut-${item.id}`}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  handleResetSingleShortcut(item);
                                }}
                                sx={{
                                  p: 0.4,
                                  color: '#FBBF24',
                                  bgcolor: 'rgba(245, 158, 11, 0.10)',
                                  '&:hover': {
                                    bgcolor: 'rgba(245, 158, 11, 0.22)',
                                  },
                                }}
                              >
                                <RestartAlt sx={{ fontSize: 16 }} />
                              </IconButton>
                            </Tooltip>
                          )}
                        </Box>
                      </Box>
                    );
                  })}
                </Box>
              </Collapse>
            </Box>
          ))
        )}

        <Box
          sx={{
            p: 1.25,
            borderRadius: 1.5,
            bgcolor: 'rgba(99, 102, 241, 0.06)',
            border: '1px solid rgba(99, 102, 241, 0.18)',
            display: 'flex',
            alignItems: 'center',
            gap: 1,
          }}
        >
          <InfoOutlined sx={{ color: '#818CF8', fontSize: 16, flexShrink: 0 }} />
          <Typography sx={{ fontSize: '0.73rem', color: 'text.secondary' }}>
            On macOS, you can use <code style={{ color: 'inherit', fontWeight: 600 }}>Cmd</code> in
            place of <code style={{ color: 'inherit', fontWeight: 600 }}>Ctrl</code> for all global
            shortcuts.
          </Typography>
        </Box>
      </Box>

      {/* Sub-dialog 1: Capture New Shortcut */}
      <Dialog
        open={Boolean(editingShortcut && !conflictState)}
        onClose={() => setEditingShortcut(null)}
        aria-label="Change Shortcut"
        data-testid="shortcut-capture-dialog"
        maxWidth="xs"
        fullWidth
        slotProps={{
          paper: {
            sx: (theme) => ({
              bgcolor: theme.palette.mode === 'light' ? '#FFFFFF' : '#111827',
              backgroundImage: 'none',
              border: '1px solid rgba(99, 102, 241, 0.4)',
              borderRadius: 2.5,
              boxShadow: '0 24px 48px rgba(0, 0, 0, 0.95)',
              p: 2.5,
              display: 'flex',
              flexDirection: 'column',
              gap: 2,
            }),
          },
          backdrop: {
            sx: {
              bgcolor: 'rgba(0, 0, 0, 0.76)',
              backdropFilter: 'blur(6px)',
            },
          },
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.25 }}>
          <KeyboardOutlined sx={{ color: '#818CF8' }} />
          <Typography variant="h6" fontWeight={600} fontSize="1rem">
            Change Shortcut
          </Typography>
        </Box>
        <Typography variant="body2" color="text.secondary" sx={{ lineHeight: 1.5 }}>
          Press the new key combination for{' '}
          <strong style={{ color: 'inherit' }}>{editingShortcut?.label}</strong>:
        </Typography>
        <Box
          sx={{
            py: 2.25,
            px: 2,
            borderRadius: 2,
            bgcolor: 'rgba(7, 10, 16, 0.85)',
            border: '1px dashed rgba(99, 102, 241, 0.5)',
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            gap: 1,
          }}
        >
          <Typography
            variant="caption"
            sx={{
              color: '#818CF8',
              fontFamily: 'monospace',
              fontWeight: 600,
            }}
          >
            Listening for key combination...
          </Typography>
          <Typography variant="caption" color="text.secondary">
            Current:{' '}
            <code style={{ color: '#E2E8F0' }}>
              {(editingShortcut && shortcuts[editingShortcut.id]) || 'Unassigned'}
            </code>
          </Typography>
        </Box>
        <Box sx={{ display: 'flex', justifyContent: 'space-between', gap: 1 }}>
          <Button
            size="small"
            color="warning"
            variant="outlined"
            onClick={() => {
              if (editingShortcut) {
                updateShortcuts({
                  ...shortcuts,
                  [editingShortcut.id]: '',
                });
                setEditingShortcut(null);
              }
            }}
          >
            Unbind
          </Button>
          <Button size="small" variant="outlined" onClick={() => setEditingShortcut(null)}>
            Cancel
          </Button>
        </Box>
      </Dialog>

      {/* Sub-dialog 2: Conflict Resolution */}
      <Dialog
        open={Boolean(conflictState)}
        onClose={() => {
          setConflictState(null);
          setEditingShortcut(null);
        }}
        aria-label="Shortcut Conflict"
        data-testid="shortcut-conflict-dialog"
        maxWidth="xs"
        fullWidth
        slotProps={{
          paper: {
            sx: (theme) => ({
              bgcolor: theme.palette.mode === 'light' ? '#FFFFFF' : '#111827',
              backgroundImage: 'none',
              border: '1px solid rgba(245, 158, 11, 0.45)',
              borderRadius: 2.5,
              boxShadow: '0 24px 48px rgba(0, 0, 0, 0.95)',
              p: 2.5,
              display: 'flex',
              flexDirection: 'column',
              gap: 2,
            }),
          },
          backdrop: {
            sx: {
              bgcolor: 'rgba(0, 0, 0, 0.80)',
              backdropFilter: 'blur(6px)',
            },
          },
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.25 }}>
          <WarningAmberRounded sx={{ color: '#F59E0B' }} />
          <Typography variant="h6" fontWeight={600} fontSize="1rem">
            Shortcut Already Mapped
          </Typography>
        </Box>
        <Typography variant="body2" color="text.secondary" sx={{ lineHeight: 1.55 }}>
          The shortcut{' '}
          <code
            style={{
              color: '#FBBF24',
              fontWeight: 600,
              background: 'rgba(245, 158, 11, 0.14)',
              padding: '2px 6px',
              borderRadius: 4,
            }}
          >
            {conflictState?.combo}
          </code>{' '}
          is already assigned to{' '}
          <strong style={{ color: 'inherit' }}>{conflictState?.conflictingLabel}</strong>. Do you
          want to cancel or assign it to{' '}
          <strong style={{ color: 'inherit' }}>{conflictState?.targetLabel}</strong> and remove it
          from <strong style={{ color: 'inherit' }}>{conflictState?.conflictingLabel}</strong>?
        </Typography>
        <Box sx={{ display: 'flex', justifyContent: 'flex-end', gap: 1.25 }}>
          <Button
            size="small"
            variant="outlined"
            onClick={() => {
              setConflictState(null);
              setEditingShortcut(null);
            }}
          >
            Cancel
          </Button>
          <Button
            size="small"
            variant="contained"
            color="warning"
            onClick={() => {
              if (conflictState) {
                updateShortcuts({
                  ...shortcuts,
                  [conflictState.conflictingId]: '',
                  [conflictState.targetId]: conflictState.combo,
                });
                setConflictState(null);
                setEditingShortcut(null);
              }
            }}
          >
            Reassign Shortcut
          </Button>
        </Box>
      </Dialog>
    </>
  );
}
