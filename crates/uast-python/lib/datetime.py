"""datetime: dates, times and spans of time (a subset of CPython's).

Times are naive or in UTC; other zones are fixed offsets."""

import calendar as _calendar
import time as _time

MINYEAR = 1
MAXYEAR = 9999

_DAY = 86400


def _ordinal(year, month, day):
    return _calendar._ordinal(year, month, day)


def _from_ordinal(n):
    """(year, month, day) of day `n`, where 0001-01-01 is day 1."""
    n -= 1
    n400, n = divmod(n, 146097)
    year = n400 * 400 + 1
    n100, n = divmod(n, 36524)
    n4, n = divmod(n, 1461)
    n1, n = divmod(n, 365)
    year += n100 * 100 + n4 * 4 + n1
    if n1 == 4 or n100 == 4:
        return year - 1, 12, 31
    month = 1
    while True:
        days = _calendar.mdays[month] + (1 if month == 2 and _calendar.isleap(year) else 0)
        if n < days:
            return year, month, n + 1
        n -= days
        month += 1


class timedelta:
    def __init__(self, days=0, seconds=0, microseconds=0, milliseconds=0,
                 minutes=0, hours=0, weeks=0):
        total = (((weeks * 7 + days) * 24 + hours) * 60 + minutes) * 60 + seconds
        micro = round(total * 1000000 + milliseconds * 1000 + microseconds)
        self._micro = int(micro)
        d, rest = divmod(self._micro, _DAY * 1000000)
        self.days = d
        self.seconds = rest // 1000000
        self.microseconds = rest % 1000000

    def total_seconds(self):
        return self._micro / 1000000

    def __add__(self, other):
        if isinstance(other, timedelta):
            return timedelta(microseconds=self._micro + other._micro)
        return NotImplemented

    def __radd__(self, other):
        return self.__add__(other)

    def __sub__(self, other):
        if isinstance(other, timedelta):
            return timedelta(microseconds=self._micro - other._micro)
        return NotImplemented

    def __neg__(self):
        return timedelta(microseconds=-self._micro)

    def __mul__(self, n):
        return timedelta(microseconds=self._micro * n)

    def __rmul__(self, n):
        return self.__mul__(n)

    def __eq__(self, other):
        return isinstance(other, timedelta) and self._micro == other._micro

    def __lt__(self, other):
        return self._micro < other._micro

    def __le__(self, other):
        return self._micro <= other._micro

    def __gt__(self, other):
        return self._micro > other._micro

    def __ge__(self, other):
        return self._micro >= other._micro

    def __hash__(self):
        return hash(self._micro)

    def __bool__(self):
        return self._micro != 0

    def __repr__(self):
        parts = []
        if self.days:
            parts.append("days=%d" % self.days)
        if self.seconds:
            parts.append("seconds=%d" % self.seconds)
        if self.microseconds:
            parts.append("microseconds=%d" % self.microseconds)
        return "datetime.timedelta(%s)" % ", ".join(parts)

    def __str__(self):
        minutes, seconds = divmod(self.seconds, 60)
        hours, minutes = divmod(minutes, 60)
        s = "%d:%02d:%02d" % (hours, minutes, seconds)
        if self.microseconds:
            s += ".%06d" % self.microseconds
        if self.days:
            s = "%d day%s, " % (self.days, "" if abs(self.days) == 1 else "s") + s
        return s


class tzinfo:
    pass


class timezone(tzinfo):
    def __init__(self, offset, name=None):
        self._offset = offset
        self._name = name

    def utcoffset(self, dt):
        return self._offset

    def tzname(self, dt):
        if self._name is not None:
            return self._name
        if not self._offset:
            return "UTC"
        return "UTC" + _offset_text(self._offset, ":")

    def __eq__(self, other):
        return isinstance(other, timezone) and self._offset == other._offset

    def __hash__(self):
        return hash(self._offset)

    def __repr__(self):
        if not self._offset:
            return "datetime.timezone.utc"
        return "datetime.timezone(%r)" % (self._offset,)


timezone.utc = timezone(timedelta(0))


def _offset_text(offset, sep):
    """An offset as +HH<sep>MM, with seconds and microseconds when there
    are any, as CPython writes it in isoformat, tzname and %z."""
    micro = (offset.days * _DAY + offset.seconds) * 1000000 + offset.microseconds
    sign = "+"
    if micro < 0:
        sign = "-"
        micro = -micro
    seconds, us = divmod(micro, 1000000)
    hours, rest = divmod(seconds, 3600)
    minutes, seconds = divmod(rest, 60)
    text = "%s%02d%s%02d" % (sign, hours, sep, minutes)
    if seconds or us:
        text += "%s%02d" % (sep, seconds)
    if us:
        text += ".%06d" % us
    return text


class date:
    def __init__(self, year, month, day):
        if not 1 <= month <= 12:
            raise ValueError("month must be in 1..12")
        if not 1 <= day <= _calendar.monthrange(year, month)[1]:
            raise ValueError("day is out of range for month")
        self.year = year
        self.month = month
        self.day = day

    @classmethod
    def today(cls):
        t = datetime.fromtimestamp(_time.time())
        return date(t.year, t.month, t.day)

    @classmethod
    def fromordinal(cls, n):
        y, m, d = _from_ordinal(n)
        return date(y, m, d)

    @classmethod
    def fromisoformat(cls, text):
        y, m, d = text[:10].split("-")
        return date(int(y), int(m), int(d))

    def toordinal(self):
        return _ordinal(self.year, self.month, self.day)

    def weekday(self):
        return (self.toordinal() + 6) % 7

    def isoweekday(self):
        return self.weekday() + 1

    def replace(self, year=None, month=None, day=None):
        return date(self.year if year is None else year,
                    self.month if month is None else month,
                    self.day if day is None else day)

    def isoformat(self):
        return "%04d-%02d-%02d" % (self.year, self.month, self.day)

    def strftime(self, fmt):
        return _strftime(fmt, self.year, self.month, self.day, 0, 0, 0, 0)

    def __format__(self, fmt):
        # `f"{d:%Y-%m-%d}"`: a spec is a strftime format; none is str().
        if not isinstance(fmt, str):
            raise TypeError("__format__() argument 1 must be str, not %s"
                            % type(fmt).__name__)
        if len(fmt) != 0:
            return self.strftime(fmt)
        return str(self)

    def timetuple(self):
        return (self.year, self.month, self.day, 0, 0, 0, self.weekday(),
                self.toordinal() - _ordinal(self.year, 1, 1) + 1, -1)

    def __add__(self, other):
        if isinstance(other, timedelta):
            return date.fromordinal(self.toordinal() + other.days)
        return NotImplemented

    def __radd__(self, other):
        return self.__add__(other)

    def __sub__(self, other):
        if isinstance(other, timedelta):
            return date.fromordinal(self.toordinal() - other.days)
        if isinstance(other, date):
            return timedelta(days=self.toordinal() - other.toordinal())
        return NotImplemented

    def _key(self):
        return (self.year, self.month, self.day)

    def __eq__(self, other):
        return isinstance(other, date) and self._key() == other._key()

    def __lt__(self, other):
        return self._key() < other._key()

    def __le__(self, other):
        return self._key() <= other._key()

    def __gt__(self, other):
        return self._key() > other._key()

    def __ge__(self, other):
        return self._key() >= other._key()

    def __hash__(self):
        return hash(self._key())

    def __repr__(self):
        return "datetime.date(%d, %d, %d)" % (self.year, self.month, self.day)

    def __str__(self):
        return self.isoformat()


class datetime(date):
    def __init__(self, year, month, day, hour=0, minute=0, second=0,
                 microsecond=0, tzinfo=None):
        date.__init__(self, year, month, day)
        if not 0 <= hour <= 23 or not 0 <= minute <= 59 or not 0 <= second <= 59:
            raise ValueError("time is out of range")
        self.hour = hour
        self.minute = minute
        self.second = second
        self.microsecond = microsecond
        self.tzinfo = tzinfo

    @classmethod
    def fromtimestamp(cls, t, tz=None):
        """In UTC: there is no local zone but UTC here."""
        whole = int(t // 1)
        micro = int(round((t - whole) * 1000000))
        days, rest = divmod(whole, _DAY)
        y, m, d = _from_ordinal(days + _ordinal(1970, 1, 1))
        hour, rest = divmod(rest, 3600)
        minute, second = divmod(rest, 60)
        dt = datetime(y, m, d, hour, minute, second, micro, tz)
        if tz is not None and tz.utcoffset(dt):
            return (dt + tz.utcoffset(dt)).replace(tzinfo=tz)
        return dt

    @classmethod
    def utcfromtimestamp(cls, t):
        return cls.fromtimestamp(t)

    @classmethod
    def now(cls, tz=None):
        return cls.fromtimestamp(_time.time(), tz)

    @classmethod
    def utcnow(cls):
        return cls.fromtimestamp(_time.time())

    @classmethod
    def combine(cls, d, t=None, tzinfo=None):
        return datetime(d.year, d.month, d.day, tzinfo=tzinfo)

    @classmethod
    def strptime(cls, text, fmt):
        return _strptime(text, fmt)

    @classmethod
    def fromisoformat(cls, text):
        d = date.fromisoformat(text)
        hour = minute = second = 0
        if len(text) > 10:
            clock = text[11:19].split(":")
            hour = int(clock[0])
            if len(clock) > 1:
                minute = int(clock[1])
            if len(clock) > 2:
                second = int(clock[2])
        return datetime(d.year, d.month, d.day, hour, minute, second)

    def date(self):
        return date(self.year, self.month, self.day)

    def utcoffset(self):
        if self.tzinfo is None:
            return None
        return self.tzinfo.utcoffset(self)

    def replace(self, year=None, month=None, day=None, hour=None, minute=None,
                second=None, microsecond=None, tzinfo=True):
        return datetime(self.year if year is None else year,
                        self.month if month is None else month,
                        self.day if day is None else day,
                        self.hour if hour is None else hour,
                        self.minute if minute is None else minute,
                        self.second if second is None else second,
                        self.microsecond if microsecond is None else microsecond,
                        self.tzinfo if tzinfo is True else tzinfo)

    def astimezone(self, tz=None):
        if tz is None:
            tz = timezone.utc
        offset = self.utcoffset() or timedelta(0)
        utc = (self - offset).replace(tzinfo=None)
        return (utc + tz.utcoffset(utc)).replace(tzinfo=tz)

    def _seconds(self):
        days = self.toordinal() - _ordinal(1970, 1, 1)
        total = ((days * 24 + self.hour) * 60 + self.minute) * 60 + self.second
        offset = self.utcoffset()
        if offset is not None:
            total -= offset.days * _DAY + offset.seconds
        return total

    def timestamp(self):
        return self._seconds() + self.microsecond / 1000000

    def timetuple(self):
        return (self.year, self.month, self.day, self.hour, self.minute,
                self.second, self.weekday(),
                self.toordinal() - _ordinal(self.year, 1, 1) + 1, -1)

    def utctimetuple(self):
        offset = self.utcoffset()
        t = self
        if offset:
            t = (self - offset).replace(tzinfo=None)
        return (t.year, t.month, t.day, t.hour, t.minute, t.second,
                t.weekday(), t.toordinal() - _ordinal(t.year, 1, 1) + 1, 0)

    def isoformat(self, sep="T", timespec="auto"):
        s = "%04d-%02d-%02d%s%02d:%02d:%02d" % (
            self.year, self.month, self.day, sep, self.hour, self.minute,
            self.second)
        if self.microsecond:
            s += ".%06d" % self.microsecond
        offset = self.utcoffset()
        if offset is not None:
            s += _offset_text(offset, ":")
        return s

    def strftime(self, fmt):
        return _strftime(fmt, self.year, self.month, self.day, self.hour,
                         self.minute, self.second, self.microsecond, self)

    def _micro(self):
        return self._seconds() * 1000000 + self.microsecond

    def __add__(self, other):
        if isinstance(other, timedelta):
            micro = (self.toordinal() * _DAY + self.hour * 3600 +
                     self.minute * 60 + self.second) * 1000000 + self.microsecond + other._micro
            seconds, us = divmod(micro, 1000000)
            days, rest = divmod(seconds, _DAY)
            y, m, d = _from_ordinal(days)
            hour, rest = divmod(rest, 3600)
            minute, second = divmod(rest, 60)
            return datetime(y, m, d, hour, minute, second, us, self.tzinfo)
        return NotImplemented

    def __radd__(self, other):
        return self.__add__(other)

    def __sub__(self, other):
        if isinstance(other, timedelta):
            return self + (-other)
        if isinstance(other, datetime):
            return timedelta(microseconds=self._micro() - other._micro())
        return NotImplemented

    def _key(self):
        return self._micro()

    def __eq__(self, other):
        return isinstance(other, datetime) and self._key() == other._key()

    # A class defining `__eq__` has no hash of its own unless it defines
    # one too, as in CPython.
    def __hash__(self):
        return hash(self._key())

    def __repr__(self):
        parts = [self.year, self.month, self.day, self.hour, self.minute]
        if self.second or self.microsecond:
            parts.append(self.second)
        if self.microsecond:
            parts.append(self.microsecond)
        text = ", ".join([str(p) for p in parts])
        if self.tzinfo is not None:
            text += ", tzinfo=%r" % (self.tzinfo,)
        return "datetime.datetime(%s)" % text

    def __str__(self):
        return self.isoformat(" ")


def _strftime(fmt, year, month, day, hour, minute, second, microsecond,
              moment=None):
    # `moment`, an aware datetime's own, is asked for its offset only by
    # %z and for its zone's name only by %Z, as CPython asks.
    out = []
    i = 0
    while i < len(fmt):
        c = fmt[i]
        if c != "%" or i + 1 == len(fmt):
            out.append(c)
            i += 1
            continue
        k = fmt[i + 1]
        i += 2
        wd = _calendar.weekday(year, month, day)
        if k == "Y":
            out.append("%04d" % year)
        elif k == "y":
            out.append("%02d" % (year % 100))
        elif k == "m":
            out.append("%02d" % month)
        elif k == "d":
            out.append("%02d" % day)
        elif k == "H":
            out.append("%02d" % hour)
        elif k == "I":
            out.append("%02d" % ((hour - 1) % 12 + 1))
        elif k == "p":
            out.append("AM" if hour < 12 else "PM")
        elif k == "M":
            out.append("%02d" % minute)
        elif k == "S":
            out.append("%02d" % second)
        elif k == "f":
            out.append("%06d" % microsecond)
        elif k == "j":
            out.append("%03d" % (_ordinal(year, month, day) - _ordinal(year, 1, 1) + 1))
        elif k == "a":
            out.append(_calendar.day_abbr[wd])
        elif k == "A":
            out.append(_calendar.day_name[wd])
        elif k == "b":
            out.append(_calendar.month_abbr[month])
        elif k == "B":
            out.append(_calendar.month_name[month])
        elif k == "w":
            out.append(str((wd + 1) % 7))
        elif k == "z":
            offset = None if moment is None else moment.utcoffset()
            if offset is not None:
                out.append(_offset_text(offset, ""))
        elif k == "Z":
            zone = None
            if moment is not None and moment.tzinfo is not None:
                zone = moment.tzinfo.tzname(moment)
            if zone is not None:
                out.append(zone)
        elif k == "c":
            # The C locale's forms, as CPython gives them by default.
            out.append("%s %s %2d %02d:%02d:%02d %04d" % (
                _calendar.day_abbr[wd], _calendar.month_abbr[month], day,
                hour, minute, second, year))
        elif k == "x":
            out.append("%02d/%02d/%02d" % (month, day, year % 100))
        elif k == "X":
            out.append("%02d:%02d:%02d" % (hour, minute, second))
        elif k == "%":
            out.append("%")
        else:
            out.append("%" + k)
    return "".join(out)


def _strptime(text, fmt):
    fields = {"Y": 1900, "m": 1, "d": 1, "H": 0, "M": 0, "S": 0}
    i = 0
    j = 0
    while i < len(fmt):
        c = fmt[i]
        if c == "%" and i + 1 < len(fmt):
            k = fmt[i + 1]
            i += 2
            width = 4 if k == "Y" else 2
            start = j
            while j < len(text) and j - start < width and text[j].isdigit():
                j += 1
            if start == j:
                raise ValueError("time data %r does not match format %r" % (text, fmt))
            fields[k] = int(text[start:j])
        else:
            if j >= len(text) or text[j] != c:
                raise ValueError("time data %r does not match format %r" % (text, fmt))
            i += 1
            j += 1
    if j != len(text):
        raise ValueError("unconverted data remains: %s" % text[j:])
    return datetime(fields["Y"], fields["m"], fields["d"], fields["H"],
                    fields["M"], fields["S"])
