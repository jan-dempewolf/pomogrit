// Exercise state shared by the main window's components.

import { writable } from 'svelte/store';
import type { ExerciseState } from '$lib/types';

/** `null` until the first state has been received from Rust. */
export const exerciseState = writable<ExerciseState | null>(null);
