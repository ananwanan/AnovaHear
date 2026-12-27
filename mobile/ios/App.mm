#import <AVFAudio/AVFAudio.h>
#import <UIKit/UIKit.h>

#include "RemoteIO.hpp"

#include <cstdio>
#include <cstdlib>
#include <memory>

using m7::Stop;

static BOOL permitted() {
    return AVAudioApplication.sharedInstance.recordPermission ==
           AVAudioApplicationRecordPermissionGranted;
}

static UILabel* label(NSString* text) {
    UILabel* result = [UILabel new];
    result.numberOfLines = 0;
    result.text = text;
    return result;
}

static NSString* kind(AVAudioSessionPortDescription* port) {
    if (!port) return @"none";
    if ([port.portType isEqual:AVAudioSessionPortUSBAudio]) return @"USB";
    if ([port.portType isEqual:AVAudioSessionPortBluetoothHFP]) return @"HFP";
    if ([port.portType isEqual:AVAudioSessionPortBluetoothA2DP]) return @"A2DP";
    if ([port.portType isEqual:AVAudioSessionPortBluetoothLE]) return @"Bluetooth LE";
    return @"other";
}

@interface Bench : UIViewController
- (void)stop:(Stop)reason;
@end

@implementation Bench {
    UISegmentedControl* _route;
    UISwitch* _isolated;
    UILabel *_status, *_inventory, *_report, *_caption, *_remote;
    NSTimer* _timer;
    uint64_t _expires, _lastCheck;
    unsigned _example;
    BOOL _prepared, _quarantined;
    // Private session-local UIDs only. Never render or persist them.
    NSString *_selectedInput, *_selectedOutput;
    double _period;
    NSInteger _inputs, _outputs;
    std::shared_ptr<ios_bench::Callback> _run;
    NSNotificationCenter* _events;
    NSMutableArray* _observers;
}

- (UIButton*)button:(NSString*)title action:(SEL)action {
    UIButton* result = [UIButton buttonWithType:UIButtonTypeSystem];
    result.configuration = UIButtonConfiguration.tintedButtonConfiguration;
    [result setTitle:title forState:UIControlStateNormal];
    [result addTarget:self action:action forControlEvents:UIControlEventTouchUpInside];
    return result;
}

- (void)viewDidLoad {
    [super viewDidLoad];
    self.view.backgroundColor = UIColor.systemBackgroundColor;
    UIScrollView* scroll = [UIScrollView new];
    scroll.translatesAutoresizingMaskIntoConstraints = NO;
    [self.view addSubview:scroll];
    UILabel* heading = label(@"AnovaHear · iOS bench");
    heading.font = [UIFont preferredFontForTextStyle:UIFontTextStyleTitle2];
    _status = label(@"Muted. No capture.");
    _inventory = label(@"");
    _report = label(@"");
    _report.font = [UIFont monospacedSystemFontOfSize:13 weight:UIFontWeightRegular];
    _caption = label(@"");
    _remote = label(@"");
    _route = [[UISegmentedControl alloc] initWithItems:@[@"USB bench", @"HFP silent probe"]];
    _route.selectedSegmentIndex = 0;
    _isolated = [UISwitch new];
    _isolated.accessibilityLabel = @"Isolated load and independent protection verified";
    [_isolated addTarget:self action:@selector(confirm) forControlEvents:UIControlEventValueChanged];
    UIStackView* controls = [[UIStackView alloc] initWithArrangedSubviews:@[
        heading, label(@"Generated source only. No listener. HFP always outputs silence."),
        _status, [self button:@"Request microphone permission" action:@selector(permission)],
        _route, [self button:@"Prepare selected route" action:@selector(prepare)], _inventory,
        label(@"I verified an isolated load, independent limiter and hard mute."), _isolated,
        [self button:@"Start capture" action:@selector(start)],
        [self button:@"Mute and stop" action:@selector(mute)],
        [self button:@"Next synthetic caption" action:@selector(caption)], _caption,
        label(@"Optional foreground keyboard • S requests status, M mutes."),
        [self button:@"Simulate remote status" action:@selector(remoteStatus)], _remote,
        [self button:@"Simulate remote mute" action:@selector(remoteMute)], _report
    ]];
    controls.translatesAutoresizingMaskIntoConstraints = NO;
    controls.axis = UILayoutConstraintAxisVertical;
    controls.spacing = 10;
    [scroll addSubview:controls];
    UILayoutGuide* safe = self.view.safeAreaLayoutGuide;
    [NSLayoutConstraint activateConstraints:@[
        [scroll.topAnchor constraintEqualToAnchor:safe.topAnchor],
        [scroll.bottomAnchor constraintEqualToAnchor:safe.bottomAnchor],
        [scroll.leadingAnchor constraintEqualToAnchor:safe.leadingAnchor constant:16],
        [scroll.trailingAnchor constraintEqualToAnchor:safe.trailingAnchor constant:-16],
        [controls.topAnchor constraintEqualToAnchor:scroll.contentLayoutGuide.topAnchor constant:12],
        [controls.bottomAnchor constraintEqualToAnchor:scroll.contentLayoutGuide.bottomAnchor constant:-12],
        [controls.leadingAnchor constraintEqualToAnchor:scroll.contentLayoutGuide.leadingAnchor],
        [controls.trailingAnchor constraintEqualToAnchor:scroll.contentLayoutGuide.trailingAnchor],
        [controls.widthAnchor constraintEqualToAnchor:scroll.frameLayoutGuide.widthAnchor]
    ]];
    __weak Bench* weakSelf = self;
    _timer = [NSTimer timerWithTimeInterval:0.025 repeats:YES block:^(NSTimer*) {
        [weakSelf watch];
    }];
    [NSRunLoop.mainRunLoop addTimer:_timer forMode:NSRunLoopCommonModes];
}

- (void)dealloc {
    [_timer invalidate];
}

- (void)permission {
    if (_prepared || _run) return;
    [AVAudioApplication requestRecordPermissionWithCompletionHandler:^(BOOL granted) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (self->_prepared || self->_run) return;
            self->_status.text = granted ? @"Permission granted. Prepare a route."
                                         : @"Permission denied. Still muted.";
        });
    }];
}

- (AVAudioSessionPort)port {
    return _route.selectedSegmentIndex == 0 ? AVAudioSessionPortUSBAudio
                                            : AVAudioSessionPortBluetoothHFP;
}

- (void)inspect {
    AVAudioSession* audio = AVAudioSession.sharedInstance;
    unsigned usb = 0, hfp = 0;
    for (AVAudioSessionPortDescription* input in audio.availableInputs) {
        usb += [input.portType isEqual:AVAudioSessionPortUSBAudio];
        hfp += [input.portType isEqual:AVAudioSessionPortBluetoothHFP];
    }
    AVAudioSessionRouteDescription* route = audio.currentRoute;
    _inventory.text = [NSString stringWithFormat:
        @"Inputs USB %u, HFP %u\nCurrent %@ → %@, %.0f Hz, %ld → %ld hardware channels, %.3f ms I/O",
        usb, hfp, kind(route.inputs.firstObject), kind(route.outputs.firstObject), audio.sampleRate,
        (long)audio.inputNumberOfChannels, (long)audio.outputNumberOfChannels,
        audio.IOBufferDuration * 1000];
}

- (void)prepare {
    if (_run || _quarantined) return;
    [self stop:Stop::manual];
    if (!permitted()) {
        _status.text = @"Microphone permission required. Muted.";
        return;
    }
    AVAudioSession* audio = AVAudioSession.sharedInstance;
#if __IPHONE_OS_VERSION_MAX_ALLOWED >= 260000
    constexpr auto handsFree = AVAudioSessionCategoryOptionAllowBluetoothHFP;
#else
    constexpr auto handsFree = AVAudioSessionCategoryOptionAllowBluetooth;
#endif
    const AVAudioSessionCategoryOptions options = _route.selectedSegmentIndex == 0 ? 0 : handsFree;
    if (![audio setCategory:AVAudioSessionCategoryPlayAndRecord mode:AVAudioSessionModeDefault
                    options:options error:nullptr] ||
        ![audio setPreferredSampleRate:48000 error:nullptr] ||
        ![audio setPreferredIOBufferDuration:0.002 error:nullptr] || ![audio setActive:YES error:nullptr]) {
        _status.text = @"Audio session unavailable. Muted.";
        return;
    }
    _prepared = YES;
    _route.enabled = NO;
    [self inspect];
    AVAudioSessionPortDescription* selected = nil;
    unsigned count = 0;
    for (AVAudioSessionPortDescription* port in audio.availableInputs) {
        if ([port.portType isEqual:self.port]) {
            selected = port;
            ++count;
        }
    }
    if (count != 1 || !selected.UID.length || ![audio setPreferredInput:selected error:nullptr]) {
        [self stop:Stop::route];
        _status.text = @"Need exactly one matching input. Muted.";
        return;
    }
    _selectedInput = [selected.UID copy];
    _status.text = @"Prepared. Check both endpoints and the measured rate before starting.";
}

- (BOOL)matches {
    AVAudioSession* audio = AVAudioSession.sharedInstance;
    AVAudioSessionRouteDescription* route = audio.currentRoute;
    return route.inputs.count == 1 && route.outputs.count == 1 &&
           [route.inputs.firstObject.portType isEqual:self.port] &&
           [route.outputs.firstObject.portType isEqual:self.port] &&
           [route.inputs.firstObject.UID isEqual:_selectedInput] && _selectedOutput.length &&
           [route.outputs.firstObject.UID isEqual:_selectedOutput] &&
           audio.sampleRate == 48000 && audio.IOBufferDuration == _period &&
           _inputs > 0 && _inputs == audio.inputNumberOfChannels &&
           _outputs > 0 && _outputs == audio.outputNumberOfChannels;
}

- (void)observe:(NSNotificationName)name reason:(Stop)reason {
    // A notification can arrive off-main. The captured owner survives
    // concurrent teardown and can only latch its own attempt off.
    const auto run = _run;
    id token = [_events addObserverForName:name object:nil queue:nil
        usingBlock:^(NSNotification*) { run->session.stop(reason); }];
    [_observers addObject:token];
}

- (void)observeRun:(NSNotificationCenter*)events {
    _events = events;
    _observers = [NSMutableArray array];
    [self observe:AVAudioSessionRouteChangeNotification reason:Stop::route];
    [self observe:AVAudioSessionInterruptionNotification reason:Stop::interruption];
    [self observe:AVAudioSessionMediaServicesWereLostNotification reason:Stop::device];
    [self observe:AVAudioSessionMediaServicesWereResetNotification reason:Stop::device];
    [self observe:UIApplicationWillResignActiveNotification reason:Stop::background];
}

- (void)confirm {
    if (!_isolated.on || !_prepared || _run || _quarantined) {
        _isolated.on = NO;
        return;
    }
    // Pin both endpoints to the operator's confirmation, before Start.
    [self inspect];
    AVAudioSession* audio = AVAudioSession.sharedInstance;
    _selectedOutput = [audio.currentRoute.outputs.firstObject.UID copy];
    _period = audio.IOBufferDuration;
    _inputs = audio.inputNumberOfChannels;
    _outputs = audio.outputNumberOfChannels;
    if (![self matches] || !(_period > 0 && _period * 48000 <= 4048)) {
        [self stop:Stop::route];
        _status.text = @"Need matching duplex ports at 48 kHz and a supported period. Muted.";
    }
}

- (void)start {
    if (_run || _quarantined) return;
    if (!_prepared || !_isolated.on || !permitted() || ![self matches] ||
        UIApplication.sharedApplication.applicationState != UIApplicationStateActive) {
        [self stop:Stop::config];
        _status.text = @"Prepare again and confirm bench protection. Muted.";
        return;
    }
    const auto route = _route.selectedSegmentIndex == 0 ? m7::Route::usb : m7::Route::wireless;
    _run = std::make_shared<ios_bench::Callback>(route, unsigned(std::ceil(_period * 48000)) + 48);
    [self observeRun:NSNotificationCenter.defaultCenter];
    if (!ios_bench::configure(*_run) ||
        !_run->session.arm(permitted(), [self matches], _isolated.on, 48000, 1) ||
        AudioOutputUnitStart(_run->unit) != noErr || ![self matches] || !_run->session.active()) {
        [self stop:Stop::device];
        return;
    }
    UIApplication.sharedApplication.idleTimerDisabled = YES;
    _isolated.enabled = NO;
    _report.text = @"";
    _remote.text = @"";
    _status.text = route == m7::Route::usb ? @"USB capture • protected bench output"
                                           : @"HFP capture • silent output";
}

- (void)stop:(Stop)reason {
    if (_quarantined) return;
    if (_run) _run->session.stop(reason);
    _caption.text = @"";
    _remote.text = @"";
    _isolated.on = NO;
    _isolated.enabled = YES;
    UIApplication.sharedApplication.idleTimerDisabled = NO;
    _status.text = @"Muted. Prepare again to restart.";
    if (_run) {
        if (_run->unit) {
            AudioOutputUnitStop(_run->unit);
            AudioUnitUninitialize(_run->unit);
            if (AudioComponentInstanceDispose(_run->unit) != noErr) {
                // Keep the silent context retained by the observers. Never
                // recycle its storage or inspect counters while it may run.
                _quarantined = YES;
                _status.text = @"Disposal failed. Engage independent mute and quit.";
                return;
            }
        }
        for (id token in _observers) [_events removeObserver:token];
        _observers = nil;
        _events = nil;
        _report.text = [NSString stringWithUTF8String:_run->session.report().c_str()];
        _run.reset();
    }
    if (_prepared) [AVAudioSession.sharedInstance setActive:NO error:nullptr];
    _prepared = NO;
    _route.enabled = YES;
    _selectedInput = _selectedOutput = nil;
}

- (void)watch {
    const auto now = m7::now_ns();
    if (_caption.text.length && now >= _expires) _caption.text = @"";
    if (_quarantined) return;
    if (_run && !_run->session.poll()) {
        [self stop:_run->session.reason()];
    } else if (_prepared && now - _lastCheck >= 250'000'000) {
        _lastCheck = now;
        if (!permitted()) [self stop:Stop::permission];
        else if ((_run || _isolated.on) && ![self matches]) [self stop:Stop::route];
        else if (!_run) [self inspect];
    }
}

- (void)caption {
    _caption.text = ++_example % 2 ? @"Synthetic • Gate four" : @"Synthetic • Platform two";
    _expires = m7::now_ns() + 5'000'000'000;
}

- (void)remoteStatus {
    _remote.text = _run && _run->session.active() ? @"Last query • active" : @"Last query • muted";
}

- (void)remoteMute { [self stop:Stop::remote]; }
- (void)mute { [self stop:Stop::manual]; }

- (BOOL)canBecomeFirstResponder { return YES; }

- (NSArray<UIKeyCommand*>*)keyCommands {
    return @[
        [UIKeyCommand keyCommandWithInput:@"s" modifierFlags:0 action:@selector(statusKey:)],
        [UIKeyCommand keyCommandWithInput:@"m" modifierFlags:0 action:@selector(muteKey:)]
    ];
}

- (void)statusKey:(UIKeyCommand*)key { [self remoteStatus]; }
- (void)muteKey:(UIKeyCommand*)key { [self remoteMute]; }

- (void)viewDidAppear:(BOOL)animated {
    [super viewDidAppear:animated];
    [self becomeFirstResponder];
#if TARGET_OS_SIMULATOR
    if (![NSProcessInfo.processInfo.arguments containsObject:@"--smoke"]) return;
    if (AVAudioApplication.sharedInstance.recordPermission != AVAudioApplicationRecordPermissionDenied)
        std::exit(1);
    [self prepare];
    NSArray<UIKeyCommand*>* keys = self.keyCommands;
    if (keys.count != 2 || ![keys[0].input isEqual:@"s"] || ![keys[1].input isEqual:@"m"])
        std::exit(1);
    [UIApplication.sharedApplication sendAction:keys[0].action to:self from:keys[0] forEvent:nil];
    [self caption];
    NSString* first = _caption.text;
    [self caption];
    if (_prepared || _run || ![_remote.text containsString:@"muted"] ||
        !first.length || [first isEqual:_caption.text]) std::exit(1);
    _expires = 0;
    [self watch];
    if (_caption.text.length) std::exit(1);
    [self caption];
    _run = std::make_shared<ios_bench::Callback>(m7::Route::usb, 96);
    [UIApplication.sharedApplication sendAction:keys[1].action to:self from:keys[1] forEvent:nil];
    if (_caption.text.length || _run || ![_report.text containsString:@"stop=remote"])
        std::exit(1);

    // Isolate synthetic notifications from system observers. No permission
    // override, arming, session activation, capture or audio unit here.
    const auto checkEvent = [&](NSNotificationName event, Stop reason) {
        self->_run = std::make_shared<ios_bench::Callback>(m7::Route::usb, 96);
        [self observeRun:[NSNotificationCenter new]];
        [self->_events postNotificationName:event object:nil];
        if (self->_run->session.reason() != reason) std::exit(1);
        [self watch];
        if (self->_run || self->_events || !self->_report.text.length) std::exit(1);
    };
    checkEvent(AVAudioSessionRouteChangeNotification, Stop::route);
    checkEvent(AVAudioSessionInterruptionNotification, Stop::interruption);
    checkEvent(UIApplicationWillResignActiveNotification, Stop::background);
    std::puts("M7 iOS denied and companion smoke passed");
    std::exit(0);
#endif
}

@end

@interface BenchScene : UIResponder <UIWindowSceneDelegate>
@property(nonatomic, strong) UIWindow* window;
@end

@implementation BenchScene
- (void)scene:(UIScene*)scene willConnectToSession:(UISceneSession*)session
       options:(UISceneConnectionOptions*)options {
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene*)scene];
    self.window.rootViewController = [Bench new];
    [self.window makeKeyAndVisible];
}
- (void)sceneWillResignActive:(UIScene*)scene {
    [(Bench*)self.window.rootViewController stop:Stop::background];
}
- (void)sceneDidDisconnect:(UIScene*)scene {
    [(Bench*)self.window.rootViewController stop:Stop::background];
}
@end

@interface AppDelegate : UIResponder <UIApplicationDelegate>
@end
@implementation AppDelegate
@end

int main(int argc, char** argv) {
    @autoreleasepool {
        return UIApplicationMain(argc, argv, nil, NSStringFromClass(AppDelegate.class));
    }
}
