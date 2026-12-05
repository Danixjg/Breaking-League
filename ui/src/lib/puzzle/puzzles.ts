// Hand-made example puzzles. Real ones will be cut from pro games (GRID), with
// the answer taken from what the pros did; this one shows the format.
import type { Puzzle } from './engine'

// Landmarks on Summoner's Rift, in map units.
const DRAGON = { x: 9866, y: 4414 }
const RED_RED_BUFF = { x: 7100, y: 10900 }
const RED_BLUE_BUFF = { x: 11130, y: 6990 }
const BLUE_RED_BUFF = { x: 7765, y: 4020 }
const BLUE_KRUGS = { x: 8400, y: 2700 }

export const DRAGON_SETUP: Puzzle = {
  id: 'example-dragon-setup',
  title: 'Dragon setup',
  rating: 1450,
  toMove: 'Blue',
  clock: '18:40',
  objective: 'Dragon in 0:45',
  you: 'vi',
  pieces: [
    { id: 'gnar', champion: 'Gnar', name: 'Gnar', role: 'TOP', side: 'Blue', at: { x: 2300, y: 12000 } },
    { id: 'vi', champion: 'Vi', name: 'Vi', role: 'JGL', side: 'Blue', at: { x: 4300, y: 7700 } },
    { id: 'ahri', champion: 'Ahri', name: 'Ahri', role: 'MID', side: 'Blue', at: { x: 8000, y: 7000 } },
    { id: 'jinx', champion: 'Jinx', name: 'Jinx', role: 'BOT', side: 'Blue', at: { x: 12300, y: 1400 } },
    { id: 'naut', champion: 'Nautilus', name: 'Nautilus', role: 'SUP', side: 'Blue', at: { x: 11600, y: 1700 } },
    { id: 'ksante', champion: 'KSante', name: "K'Sante", role: 'TOP', side: 'Red', at: { x: 2700, y: 12800 } },
    { id: 'lee', champion: 'LeeSin', name: 'Lee Sin', role: 'JGL', side: 'Red', at: { x: 9300, y: 9300 } },
    { id: 'ori', champion: 'Orianna', name: 'Orianna', role: 'MID', side: 'Red', at: { x: 8700, y: 7900 } },
    { id: 'kaisa', champion: 'Kaisa', name: "Kai'Sa", role: 'BOT', side: 'Red', at: { x: 13200, y: 2200 } },
    { id: 'thresh', champion: 'Thresh', name: 'Thresh', role: 'SUP', side: 'Red', at: { x: 12600, y: 2300 } },
  ],
  lastSeen: { lee: RED_RED_BUFF },
  steps: [
    {
      piece: 'vi',
      prompt: 'Vi: get vision on dragon',
      target: { at: { x: 10400, y: 5500 }, r: 700 },
      ward: { x: 10400, y: 5500 },
      wrong: [
        { at: DRAGON, r: 450, reason: 'Starting dragon blind gets it stolen.' },
        { at: RED_RED_BUFF, r: 1800, reason: 'Empty camp. Lee Sin left 20 s ago.' },
        { at: RED_BLUE_BUFF, r: 900, reason: 'Too deep. You walk into Lee Sin and Orianna.' },
        { at: BLUE_RED_BUFF, r: 900, reason: 'Farming now hands them the dragon.' },
        { at: BLUE_KRUGS, r: 900, reason: 'Farming now hands them the dragon.' },
      ],
      miss: 'Not the spot. Where would Lee Sin walk in?',
      then: { lee: { x: 10500, y: 6450 }, ori: { x: 9700, y: 7000 } },
    },
    {
      piece: 'ahri',
      prompt: 'Ahri: make it 2v2',
      target: { at: { x: 9300, y: 5800 }, r: 1000 },
      wrong: [
        { at: { x: 10200, y: 9000 }, r: 1500, reason: 'Chasing Orianna leaves Vi alone.' },
        { at: { x: 8000, y: 7000 }, r: 700, reason: 'Vi is alone at dragon. Move.' },
      ],
      miss: 'Get to dragon, next to Vi.',
      then: {
        naut: { x: 10900, y: 3700 },
        jinx: { x: 10300, y: 3200 },
        lee: { x: 11400, y: 7700 },
        ori: { x: 10700, y: 8300 },
      },
    },
    {
      piece: 'vi',
      prompt: 'Vi: take it',
      target: { at: DRAGON, r: 750 },
      wrong: [{ at: { x: 11400, y: 7700 }, r: 1300, reason: "Don't chase. The dragon is the prize." }],
      miss: 'Start the dragon.',
      then: {},
    },
  ],
  solution: 'Vision first, then numbers, then the objective.',
}

export const PUZZLES: Puzzle[] = [DRAGON_SETUP]
