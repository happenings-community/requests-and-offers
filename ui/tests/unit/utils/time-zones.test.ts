import { describe, it, expect } from 'vitest';
import { DateTime } from 'luxon';
import { searchTimeZones, timeZoneLabel, timeZoneOption } from '$lib/utils/time-zones';

const winter = DateTime.fromISO('2026-12-25T12:00:00Z');
const zones = [
  'Africa/Abidjan',
  'America/New_York',
  'America/Sao_Paulo',
  'America/Toronto',
  'Asia/Calcutta',
  'Europe/London',
  'Europe/Paris'
].map((id) => timeZoneOption(id, winter));
const found = (query: string) => searchTimeZones(zones, query).map((zone) => zone.id);

describe('searching time zones', () => {
  it('finds a city that is not in the id of its zone', () => {
    expect(found('Montreal')).toEqual(['America/Toronto']);
    expect(found('lyon')).toEqual(['Europe/Paris']);
  });

  it('reads accents, spaces and underscores alike', () => {
    expect(found('Montréal')).toEqual(['America/Toronto']);
    expect(found('new york')).toEqual(['America/New_York']);
    expect(found('new_york')).toEqual(['America/New_York']);
    expect(found('São Paulo')).toEqual(['America/Sao_Paulo']);
  });

  it('finds a city under either id a browser may give its zone', () => {
    expect(found('Mumbai')).toEqual(['Asia/Calcutta']);
    expect(found('Kolkata')).toEqual(['Asia/Calcutta']);
    expect(timeZoneOption('Asia/Kolkata', winter).cities).toContain('Mumbai');
  });

  it('still finds a zone by its id, names that start with the search first', () => {
    expect(found('America/')).toEqual(['America/New_York', 'America/Sao_Paulo', 'America/Toronto']);
    expect(found('o')[0], 'Ottawa, before Boston').toBe('America/Toronto');
    expect(found('lon')[0]).toBe('Europe/London');
  });

  it.each(['UTC-5', 'utc-05:00', '-5', '-0500', 'GMT-5', 'UTC−5'])('reads %s as an offset', (q) => {
    expect(found(q)).toEqual(['America/New_York', 'America/Toronto']);
  });

  it('reads half-hour offsets, and keeps a side of UTC while the figure is typed', () => {
    expect(found('+5:30')).toEqual(['Asia/Calcutta']);
    expect(found('UTC+')).toEqual(['Asia/Calcutta', 'Europe/Paris']);
    expect(found('UTC')).toHaveLength(zones.length);
  });

  it.each(['UTC-', 'UTC-05', 'UTC-05:', 'UTC-05:0', 'UTC-05:00'])('does not empty at %s', (q) => {
    expect(found(q)).toContain('America/Toronto');
  });

  it.each(['-0', '-05', '-050', '-0500', 'UTC-050'])('does not empty at %s, with no colon', (q) => {
    expect(found(q)).not.toEqual([]);
  });

  it('reads three figures as an hour and minutes when a zone has them', () => {
    expect(found('+530')).toEqual(['Asia/Calcutta']);
    expect(found('+053')).toEqual([]);
    expect(found('-050')).toEqual(['America/New_York', 'America/Toronto']);
  });

  it('never empties while the offset of any zone is typed, however it is written', () => {
    const all = Intl.supportedValuesOf('timeZone').map((id) => timeZoneOption(id, winter));
    const written = new Set(
      all.flatMap(({ offsetLabel }) => {
        const [, sign, hh, mm] = /UTC([+-])(\d\d):(\d\d)/.exec(offsetLabel)!;
        const h = String(Number(hh));
        return [`${sign}${hh}:${mm}`, `${sign}${hh}${mm}`, `${sign}${h}:${mm}`, `${sign}${h}${mm}`];
      })
    );
    const emptied = [...written].flatMap((text) =>
      [...text]
        .map((_, i) => text.slice(0, i + 1))
        .filter((typed) => searchTimeZones(all, typed).length === 0)
    );
    expect([...new Set(emptied)]).toEqual([]);
  });

  it('returns every zone for an empty search, and none for a place it does not know', () => {
    expect(found('  ')).toHaveLength(zones.length);
    expect(found('atlantis')).toEqual([]);
  });
});

describe('the name of a time zone', () => {
  const toronto = timeZoneOption('America/Toronto', winter);

  it('gives the zone’s own city and another', () => {
    expect(timeZoneLabel(toronto)).toBe('Toronto, Montreal');
    expect(timeZoneLabel(timeZoneOption('Africa/Abidjan', winter))).toBe('Abidjan');
  });

  it('shows the city that was searched for', () => {
    expect(timeZoneLabel(toronto, 'ottawa')).toBe('Toronto, Ottawa');
  });

  it('carries the offset of the day', () => {
    expect(toronto.offsetLabel).toBe('UTC-05:00');
    expect(timeZoneOption('America/Toronto', winter.minus({ months: 6 })).offsetLabel).toBe(
      'UTC-04:00'
    );
  });
});
