pub const LONG_LOSSLESS: &[u8] = include_bytes!("../fixtures/sounds/long_lossless");
pub const STEREO_LOSSLESS: &[u8] = include_bytes!("../fixtures/sounds/stereo_lossless");
pub const DEEP_LOSSLESS: &[u8] = include_bytes!("../fixtures/sounds/deep_lossless");
pub const RAW_LOSSLESS: &[u8] = include_bytes!("../fixtures/sounds/raw_lossless");
pub const JOINT_LOSSLESS: &[u8] = include_bytes!("../fixtures/sounds/joint_lossless");
pub const CLICKS: &[u8] = include_bytes!("../fixtures/sounds/clicks");
pub const NOISE: &[u8] = include_bytes!("../fixtures/sounds/noise");
pub const SWEEP: &[u8] = include_bytes!("../fixtures/sounds/sweep");
pub const JOINT_LAYER3: &[u8] = include_bytes!("../fixtures/joint.mp3");
pub const LOW_LAYER3: &[u8] = include_bytes!("../fixtures/sounds/low_layer3");
pub const INTENSITY_LAYER3: &[u8] = include_bytes!("../fixtures/sounds/intensity_layer3");
pub const MIXED_LAYER3: &[u8] = include_bytes!("../fixtures/sounds/mixed_layer3");
pub const CLICKS_VALUES: &[f32] = &[
    0.5131133, 0.0412255, 0.1469297, 0.0154231, 0.0714735, -0.1187816, -0.0340456, -0.3928644,
    -0.0760062, 0.1620922, -0.0299026, 0.0284302,
];
pub const NOISE_VALUES: &[f32] = &[
    -0.0121548, -0.0092231, -0.0375666, -0.1042137, -0.0302889, -0.0301462, 0.0315638, -0.0548150,
    0.0534151, 0.1647205, 0.1142424, 0.0355166,
];
pub const SWEEP_VALUES: &[f32] = &[
    0.0000123, -0.0004504, -0.0008161, -0.4957946, 0.4418836, 0.3108565, -0.4554073, 0.5649225,
    0.3669779, -0.4063560, 0.4365125, 0.4841977,
];
pub const JOINT_LAYER3_VALUES: &[f32] = &[
    0.0984949, -0.1888171, -0.0746966, 0.1590434, 0.0277605, -0.0573505, -0.0002570, -0.0650306,
    -0.0632270, 0.1632786, 0.1151181, -0.1346180,
];
pub const LOW_LAYER3_VALUES: &[f32] = &[
    0.3328124, -0.2749612, -0.1740328, 0.3660167, -0.0324788, -0.3599524, 0.2293640, 0.2330305,
    -0.3476899, -0.0409537, 0.3697331, -0.1716139,
];
pub const INTENSITY_LAYER3_VALUES: &[f32] = &[
    0.0000000, 0.0000961, -0.0001890, 1.0163968, 1.5961790, -1.4796438, -0.0009275, -0.0012484,
    0.0183831, 0.0232561, 0.0609490, 0.1160668,
];
pub const MIXED_LAYER3_VALUES: &[f32] = &[
    0.0000001, -0.0218589, -0.9106214, 0.0330882, -0.0002719, 0.0002382, 0.0013807, -0.0013438,
    0.0000153, 0.0002018, -0.1725503, 0.2669194,
];
pub const JOINT: &[u8] = include_bytes!("../fixtures/joint.ogg");
pub const LOW: &[u8] = include_bytes!("../fixtures/sounds/low");
pub const JOINT_VALUES: &[f32] = &[
    0.3333648, 0.2414927, 0.4585495, 0.0009244, 0.3258720, -0.2624778, 0.1397784, 0.2714072,
    -0.0470782, -0.0655720, -0.2577623, -0.2036636,
];
pub const LOW_VALUES: &[f32] = &[
    0.3310060, 0.1390146, -0.3889739, -0.0208292, 0.3965826, -0.1031052, -0.3646823, 0.2282737,
    0.2799532, -0.3252321, -0.1869174, 0.3700612,
];
pub const HAND_MADE: &[&[(usize, usize, f32)]] = &[
    &[
        (47, 0, 3.465277),
        (611, 0, 0.000033),
        (713, 0, 0.214115),
        (1122, 0, -0.584454),
        (1560, 0, -0.196875),
        (1818, 0, -2.973599),
        (2063, 0, 0.586747),
        (2532, 0, 0.372435),
        (2574, 0, 0.546876),
        (3040, 0, -0.024056),
        (3335, 0, -0.551018),
        (3520, 0, 0.0),
    ],
    &[
        (223, 0, -0.115135),
        (423, 0, -0.104491),
        (872, 0, -0.172331),
        (934, 0, -0.363106),
        (1256, 0, 3.265042),
        (1722, 0, -0.619148),
        (1810, 0, -0.748112),
        (2229, 0, -0.013129),
        (2617, 1, -0.000575),
        (2907, 1, 2.472379),
        (2933, 1, -3.116625),
        (3283, 1, 0.083759),
    ],
];
pub const STEREO_FILE: &[u8] = include_bytes!("../fixtures/sounds/stereo_file");
pub const DEEP_FILE: &[u8] = include_bytes!("../fixtures/sounds/deep_file");
