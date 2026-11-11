"""calendar: the proleptic Gregorian calendar (a subset of CPython's)."""

MONDAY, TUESDAY, WEDNESDAY, THURSDAY, FRIDAY, SATURDAY, SUNDAY = range(7)

mdays = [0, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
day_name = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday",
            "Saturday", "Sunday"]
day_abbr = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
month_name = ["", "January", "February", "March", "April", "May", "June",
              "July", "August", "September", "October", "November",
              "December"]
month_abbr = ["", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug",
              "Sep", "Oct", "Nov", "Dec"]


class IllegalMonthError(ValueError):
    pass


def isleap(year):
    return year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)


def leapdays(y1, y2):
    y1 -= 1
    y2 -= 1
    return (y2 // 4 - y1 // 4) - (y2 // 100 - y1 // 100) + (y2 // 400 - y1 // 400)


def _days_before_year(year):
    y = year - 1
    return y * 365 + y // 4 - y // 100 + y // 400


def _days_before_month(year, month):
    days = 0
    for m in range(1, month):
        days += mdays[m]
    if month > 2 and isleap(year):
        days += 1
    return days


def _ordinal(year, month, day):
    """Days since 0001-01-01, which is day 1."""
    return _days_before_year(year) + _days_before_month(year, month) + day


def weekday(year, month, day):
    """0 is Monday."""
    return (_ordinal(year, month, day) + 6) % 7


def monthrange(year, month):
    if not 1 <= month <= 12:
        raise IllegalMonthError("bad month number %r; must be 1-12" % month)
    days = mdays[month] + (1 if month == 2 and isleap(year) else 0)
    return weekday(year, month, 1), days


def timegm(tuple):
    year, month, day, hour, minute, second = tuple[:6]
    days = _ordinal(year, month, 1) - _ordinal(1970, 1, 1) + day - 1
    return ((days * 24 + hour) * 60 + minute) * 60 + second


class Calendar:
    def __init__(self, firstweekday=0):
        self.firstweekday = firstweekday

    def getfirstweekday(self):
        return self.firstweekday % 7

    def setfirstweekday(self, firstweekday):
        self.firstweekday = firstweekday

    def iterweekdays(self):
        for i in range(self.firstweekday, self.firstweekday + 7):
            yield i % 7

    def itermonthdays2(self, year, month):
        """(day, weekday) for every day of the weeks the month touches;
        days outside the month are 0."""
        first, days = monthrange(year, month)
        before = (first - self.firstweekday) % 7
        out = []
        for i in range(before):
            out.append((0, (self.firstweekday + i) % 7))
        for d in range(1, days + 1):
            out.append((d, (first + d - 1) % 7))
        after = (7 - len(out) % 7) % 7
        for i in range(after):
            out.append((0, (first + days + i) % 7))
        return out

    def itermonthdays(self, year, month):
        return [d for d, _ in self.itermonthdays2(year, month)]

    def monthdays2calendar(self, year, month):
        days = self.itermonthdays2(year, month)
        return [days[i:i + 7] for i in range(0, len(days), 7)]

    def monthdayscalendar(self, year, month):
        days = self.itermonthdays(year, month)
        return [days[i:i + 7] for i in range(0, len(days), 7)]


def monthcalendar(year, month):
    return Calendar().monthdayscalendar(year, month)
