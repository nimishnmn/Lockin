/* lockin' calendar helpers (used by the calendar view in the bundle).
 * Plain Date maths, Monday-first weeks, ISO week numbers (week 1 holds Jan 4).
 */
(function () {
  "use strict";
  const DAY = 864e5;
  const day0 = (d) => { const x = new Date(d); x.setHours(0, 0, 0, 0); return x; };
  const addDays = (d, n) => { const x = new Date(d); x.setDate(x.getDate() + n); x.setHours(0, 0, 0, 0); return x; };
  const weekStart = (d) => { const x = day0(d); return addDays(x, -((x.getDay() + 6) % 7)); };
  const monthStart = (d) => new Date(d.getFullYear(), d.getMonth(), 1);
  const addMonths = (d, n) => new Date(d.getFullYear(), d.getMonth() + n, 1);
  const days = (start, n) => Array.from({ length: n }, (_, i) => addDays(start, i));
  const diffDays = (a, b) => Math.round((day0(a) - day0(b)) / DAY);
  function monthDays(m) {
    const s = weekStart(monthStart(m));
    const last = new Date(m.getFullYear(), m.getMonth() + 1, 0);
    const e = addDays(weekStart(last), 6);
    return days(s, diffDays(e, s) + 1);
  }
  const isoWeekStart = (y, w) => addDays(weekStart(new Date(y, 0, 4)), (w - 1) * 7);
  function isoWeek(d) {
    const ws = weekStart(d);
    const year = addDays(ws, 3).getFullYear();
    return { year, week: 1 + Math.round(diffDays(ws, isoWeekStart(year, 1)) / 7) };
  }
  const weeksInYear = (y) => isoWeek(new Date(y, 11, 28)).week;
  const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  const MONTHS_LONG = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
  const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
  const short = (d) => MONTHS[d.getMonth()] + " " + d.getDate();
  function rangeLabel(ws) {
    const we = addDays(ws, 6);
    return ws.getMonth() === we.getMonth() ? `${MONTHS[ws.getMonth()]} ${ws.getDate()} – ${we.getDate()}` : `${short(ws)} – ${short(we)}`;
  }
  const sameDay = (a, b) => diffDays(a, b) === 0;
  window.__lkCal = { addDays, weekStart, monthStart, addMonths, days, monthDays, isoWeekStart, isoWeek, weeksInYear, MONTHS, MONTHS_LONG, WEEKDAYS, rangeLabel, short, sameDay, diffDays };
})();
