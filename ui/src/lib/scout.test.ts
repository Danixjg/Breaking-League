import { describe, expect, it } from 'vitest'
import { scoutFilter, statusText, winRate } from './scout'

describe('scoutFilter', () => {
  it('turns blank fields into no filter', () => {
    expect(scoutFilter('', '', '')).toEqual({ event: null, from: null, to: null })
    expect(scoutFilter('LCS', '2026-01-01', '')).toEqual({ event: 'LCS', from: '2026-01-01', to: null })
  })
  it('swaps a reversed date range', () => {
    expect(scoutFilter('', '2026-03-01', '2026-01-01')).toEqual({ event: null, from: '2026-01-01', to: '2026-03-01' })
  })
})

describe('winRate', () => {
  it('distinguishes no known results from a zero win rate', () => {
    expect(winRate(2, 3)).toBe('67%')
    expect(winRate(0, 1)).toBe('0%')
    expect(winRate(0, 0)).toBe('N/A')
    expect(winRate(1, 2, 3)).toBe('50% of 2 known results')
  })
})

describe('statusText', () => {
  it('explains each load state', () => {
    expect(statusText({ state: 'NoData', games: 0, message: null })).toMatch(/Settings/)
    expect(statusText({ state: 'Loading', games: 0, message: null })).toMatch(/Loading/)
    expect(statusText({ state: 'Ready', games: 412, message: null })).toBe('412 games')
    expect(statusText({ state: 'Ready', games: 412, message: '1 series could not be read' })).toBe('412 games · 1 series could not be read')
    expect(statusText({ state: 'Failed', games: 0, message: 'no series.csv' })).toBe('Could not read the games: no series.csv')
  })
})
