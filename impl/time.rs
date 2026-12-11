use std::thread::sleep;
use std::time::{ Duration, Instant, SystemTime, UNIX_EPOCH };
use virtmach::{ VMAtom, VirtMach, RuntimeError, Storage, interrupts::{ time, SoftInterrupt } };
#[cfg(feature = "compile")]
use virtmach::interrupts::SoftInterruptFunction;

pub struct StdTime {
    last_until: Instant,
    tick: Duration
}

impl StdTime {
    pub fn new() -> Self {
        Self { last_until: Instant::now(), tick: Duration::ZERO }
    }

    #[allow(dead_code)]
    pub fn tick(&self) -> Duration {
        self.tick
    }

    fn pop_interval<S: Storage>(vm: &mut VirtMach<S>, op: VMAtom) -> Option<Duration> {
        let seconds = vm.stack_pop() as i64;
        let milliseconds = vm.stack_pop() as i64;
        let total = seconds * 1000 + milliseconds;
        if seconds < 0 || milliseconds < 0 {
            vm.error = RuntimeError::InterruptError(time::NAME, op, "negative interval");
            None
        } else {
            Some(Duration::from_millis(total as u64))
        }
    }

    fn civil_from_days(days: i64) -> (i64, i64, i64) {
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z.rem_euclid(146097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        (year, month, day)
    }
}

impl <S: Storage> SoftInterrupt<S> for StdTime {
    fn name(&self) -> &str {
        time::NAME
    }

    #[cfg(feature = "compile")]
    fn functions(&self) -> &'static [SoftInterruptFunction<'static>] where Self: Sized {
        &time::FUNCTIONS
    }

    fn call(&mut self, vm: &mut VirtMach<S>) {
        let op = vm.stack_pop();
        match op {
            0 => {
                if let Some(interval) = StdTime::pop_interval(vm, op) {
                    sleep(interval);
                }
            }
            1 => {
                if let Some(interval) = StdTime::pop_interval(vm, op) {
                    let deadline = self.last_until + interval;
                    let now = Instant::now();
                    if now < deadline {
                        sleep(deadline - now);
                        self.last_until = deadline;
                        vm.stack_push(1);
                    } else {
                        self.last_until = now;
                        vm.stack_push(0);
                    }
                } else {
                    vm.stack_push(0);
                }
            }
            3 => {
                if let Some(interval) = StdTime::pop_interval(vm, op) {
                    self.tick = interval;
                }
            }
            10 | 11 => {
                let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
                let seconds = since_epoch.as_secs() as i64;
                if op == 10 {
                    let of_day = seconds.rem_euclid(86400);
                    vm.stack_push((of_day / 3600) as VMAtom);
                    vm.stack_push((of_day / 60 % 60) as VMAtom);
                    vm.stack_push((of_day % 60) as VMAtom);
                    vm.stack_push(since_epoch.subsec_millis() as VMAtom);
                } else {
                    let (year, month, day) = StdTime::civil_from_days(seconds.div_euclid(86400));
                    vm.stack_push(year as VMAtom);
                    vm.stack_push(month as VMAtom);
                    vm.stack_push(day as VMAtom);
                }
            }
            _ => { vm.error = RuntimeError::UnimplementedInterruptFunc(time::NAME, op); }
        }
    }
}
