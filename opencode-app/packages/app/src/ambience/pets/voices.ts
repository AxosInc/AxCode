/**
 * What each companion says. Every line is an i18n key under `ambience.pets.say`; the English text lives in
 * `runtime/i18n/en.ts`. A pet's own pool wins over the shared pool for the same moment, so only some companions
 * talk about digging, twirling or snacks while everyone still has something to say for every moment.
 */

import type { PetID } from "../contract"

export const PET_MOMENTS = ["hello","idle","petted","trick","thrown","landed","error","walk","dash","look","snack","groom","stretch","rest","perch","sleep","dance","sing","dig","peek","twirl","follow","wave","chat","play","cuddle","startle"] as const

export type PetMoment = (typeof PET_MOMENTS)[number]

export type PetLines = Readonly<Partial<Record<PetMoment, readonly string[]>>>

/** Every pet's own lines, keyed by id and moment. */
export const VOICES: Readonly<Record<PetID, PetLines>> = {
  "snowman": {
    "hello": [
      "oh, hi. mind the puddle.",
      "still cold out here. good."
    ],
    "idle": [
      "the snow is nice today.",
      "carrot's a little crooked again.",
      "i've got coal in my pocket. don't ask.",
      "someone left footprints all over the rim.",
      "do i look melted to you?"
    ],
    "petted": [
      "that's the spot.",
      "careful, i'm mostly frost.",
      "aww, warm hands!"
    ],
    "trick": [
      "watch me wobble!",
      "ta-da! ...nobody move."
    ],
    "thrown": [
      "wheee! ...oh no.",
      "aaaaa--"
    ],
    "landed": [
      "oof. still round.",
      "i meant to land like that."
    ],
    "error": [
      "oh, that's not good.",
      "my buttons just popped off."
    ],
    "sleep": [
      "just resting my eyes...",
      "five more minutes of winter."
    ],
    "twirl": [
      "spin with me, it's dizzy!",
      "round and round..."
    ],
    "rest": [
      "standing here is most of the job.",
      "snow doesn't rush."
    ],
    "dance": [
      "wobble with me!",
      "the hat stays on, the rhythm doesn't."
    ],
    "stretch": [
      "big snow stretch.",
      "hold it... hold it..."
    ],
    "look": [
      "wait, was that a squirrel?",
      "scanning the drift..."
    ]
  },
  "block-bot": {
    "hello": [
      "unit online. hello.",
      "systems nominal. you?"
    ],
    "idle": [
      "processing... the horizon.",
      "battery 97 percent. feeling bold.",
      "i have 14 tabs of thoughts open.",
      "beep boop. that's a joke.",
      "running a quiet diagnostic. all green."
    ],
    "petted": [
      "affection received. thank you.",
      "pat.pat. pat.",
      "updating mood: happy."
    ],
    "trick": [
      "executing trick.exe",
      "watch this routine!"
    ],
    "thrown": [
      "flight mode: unexpected!",
      "trajectory... suboptimal."
    ],
    "landed": [
      "landing confirmed. 6/10.",
      "impact logged. dignity intact."
    ],
    "error": [
      "error. error. ...rebooting.",
      "that was not in the changelog."
    ],
    "look": [
      "scanning. scanning. nothing.",
      "eyes left. eyes right."
    ],
    "twirl": [
      "rotating 360 degrees.",
      "spin module: engaged."
    ],
    "dance": [
      "dance routine v2.0",
      "booting party mode..."
    ],
    "sing": [
      "beep boop beep. a song.",
      "synthesizing melody..."
    ],
    "peek": [
      "peeking around the corner.",
      "visibility: 42 percent."
    ]
  },
  "pixel-cat": {
    "hello": [
      "mrrp. hi.",
      "oh. it's you. good."
    ],
    "idle": [
      "the cursor moves, i watch it.",
      "i could nap here. i could nap anywhere.",
      "someone should dust this rail.",
      "this is my spot now, find your own.",
      "are we working or are we lounging?"
    ],
    "petted": [
      "again, please.",
      "purrrr.",
      "fine. that's acceptable."
    ],
    "trick": [
      "look at this.",
      "watch the tail!"
    ],
    "thrown": [
      "not again!",
      "mrrrow!"
    ],
    "landed": [
      "i meant to do that.",
      "landed on all fours. obviously."
    ],
    "error": [
      "hiss. something went wrong.",
      "i did not break it."
    ],
    "groom": [
      "gotta keep this fur perfect.",
      "paw. paw. tail. tail."
    ],
    "stretch": [
      "big stretch. huge stretch.",
      "tail up, back down..."
    ],
    "snack": [
      "snack time?",
      "just a little nibble."
    ],
    "sleep": [
      "napping. do not disturb.",
      "dreaming of tiny fish."
    ],
    "peek": [
      "i can see you from here.",
      "peering... carefully."
    ],
    "sing": [
      "mrrrrow~",
      "meow meow meow."
    ],
    "walk": [
      "patrolling the rim.",
      "i'll walk this way. i'll walk that way."
    ]
  },
  "snow-fox": {
    "hello": [
      "hey! you're up.",
      "oh hello, little light."
    ],
    "idle": [
      "the snow smells like morning.",
      "i think i saw something move over there.",
      "my tail is extra fluffy today.",
      "where does the rail end? i should check.",
      "quiet day. good day."
    ],
    "petted": [
      "mm, that's nice.",
      "yes, more of that.",
      "warm hands!"
    ],
    "trick": [
      "here's my best move.",
      "watch this, watch this!"
    ],
    "thrown": [
      "wheee!",
      "whoa, too high!"
    ],
    "landed": [
      "poof. soft landing.",
      "ta-da! i survived."
    ],
    "error": [
      "oh no, oh no...",
      "that's not right..."
    ],
    "dig": [
      "i smell something under here!",
      "dig dig dig dig!"
    ],
    "dash": [
      "can't catch me!",
      "zoom!"
    ],
    "snack": [
      "found a snack!",
      "don't mind if i do."
    ],
    "groom": [
      "gotta clean my paws.",
      "a quick fluff-up."
    ],
    "walk": [
      "off to explore.",
      "new path, new smells."
    ]
  },
  "little-ghost": {
    "hello": [
      "oh... you can see me?",
      "hello, softly."
    ],
    "idle": [
      "being ghosty is mostly waiting.",
      "i floated through a wall once. it was fine.",
      "do you think the bar is haunted? yes.",
      "shh. i'm practicing being quiet.",
      "i left a tiny draft somewhere."
    ],
    "petted": [
      "oh! that's nice. cold?",
      "a gentle pat. i like it.",
      "nobody usually pets the ghost."
    ],
    "trick": [
      "boo! ...did i scare you?",
      "watch me disappear... sort of."
    ],
    "thrown": [
      "wheeee! i'm floating anyway!",
      "not again! ...okay it's fun."
    ],
    "landed": [
      "oof. floats don't land hard.",
      "i'm okay. just a little see-through."
    ],
    "error": [
      "oh no. something spooked me.",
      "i'm not okay. i'm not okay."
    ],
    "peek": [
      "peekaboo.",
      "i'm hiding! sort of."
    ],
    "twirl": [
      "spin... spin... spin...",
      "i twirl when i'm happy."
    ],
    "sleep": [
      "a little ghost nap.",
      "floating on my back..."
    ],
    "dance": [
      "a spooky little shimmy.",
      "dance with a ghost!"
    ],
    "sing": [
      "oooOOOooo~",
      "a haunting little tune."
    ]
  },
  "mini-golem": {
    "hello": [
      "hrm. hello.",
      "rock. stone. good morning."
    ],
    "idle": [
      "stone doesn't hurry. stone waits.",
      "i am thinking about very old things.",
      "the pebbles are good today.",
      "rest is also work.",
      "hrm."
    ],
    "petted": [
      "hrm. warm hand.",
      "stone appreciates that.",
      "again. gently."
    ],
    "trick": [
      "golem roll!",
      "watch this rock."
    ],
    "thrown": [
      "hrm! heavy!",
      "nooo, gravity!"
    ],
    "landed": [
      "thud. expected.",
      "the ground and i are friends."
    ],
    "error": [
      "cracks. that's bad.",
      "hrm. that hurt."
    ],
    "dig": [
      "digging. good dirt.",
      "stone into stone."
    ],
    "rest": [
      "resting. as stones do.",
      "slow breath..."
    ],
    "sleep": [
      "deep earth sleep.",
      "snoring like a little mountain."
    ],
    "snack": [
      "a pebble snack.",
      "crumb of rock. good."
    ],
    "stretch": [
      "stretch the old stone.",
      "hm. that's better."
    ]
  },
  "crab": {
    "hello": [
      "click click! hi!",
      "hey! hey! over here!"
    ],
    "idle": [
      "the sand is imaginary, but i like it.",
      "click. click. click.",
      "have you seen my favorite rock?",
      "i'm sideways now. still sideways.",
      "pinch test passed."
    ],
    "petted": [
      "aw, shucks.",
      "pat pat click click.",
      "that's nice, don't pinch back."
    ],
    "trick": [
      "watch the claws!",
      "ta-da! sideways style!"
    ],
    "thrown": [
      "whoaaa!",
      "claws up!"
    ],
    "landed": [
      "click. land. good.",
      "sideways landing!"
    ],
    "error": [
      "snippy! that's wrong!",
      "clack clack no!"
    ],
    "dig": [
      "digging a little burrow.",
      "sand everywhere! love it."
    ],
    "snack": [
      "snack! snack!",
      "don't mind if i pinch it."
    ],
    "dance": [
      "crab rave, one crab.",
      "side step, side step!"
    ],
    "peek": [
      "peeking out.",
      "who's there?"
    ],
    "walk": [
      "scuttle scuttle.",
      "sideways is the right way."
    ]
  },
  "night-owl": {
    "hello": [
      "hoo. you're up late too.",
      "good evening, friend."
    ],
    "idle": [
      "the quiet hours are the best hours.",
      "i saw the whole bar from up here.",
      "my feathers are ruffled. i like it.",
      "whoo knows what the night brings.",
      "blink once if you're still awake."
    ],
    "petted": [
      "hoo, gentle.",
      "that's a lovely scritch.",
      "keep going, i'm listening."
    ],
    "trick": [
      "watch the wings!",
      "hoo's impressed?"
    ],
    "thrown": [
      "hoo! too high!",
      "feathers!"
    ],
    "landed": [
      "hoo. graceful. mostly.",
      "wings out. landed."
    ],
    "error": [
      "whoo, that's not right.",
      "the night went wrong."
    ],
    "look": [
      "watching. always watching.",
      "eyes wide open."
    ],
    "sleep": [
      "sleeping with one eye open.",
      "hoo... zzz."
    ],
    "stretch": [
      "wing stretch, left then right.",
      "big feathery stretch."
    ],
    "sing": [
      "hoo hoo hoooo~",
      "a night song."
    ],
    "peek": [
      "whoo's peeking?",
      "one eye out."
    ]
  },
  "mini-dragon": {
    "hello": [
      "rawr. hi.",
      "oh, hello, small one."
    ],
    "idle": [
      "i'm a dragon. well, a small one.",
      "my hoard is three shiny pixels.",
      "do i breathe fire? only a little.",
      "i've been practicing my roar.",
      "the bar could use a dragon."
    ],
    "petted": [
      "rawr... that's nice.",
      "dragon enjoys pats.",
      "careful, i'm warm!"
    ],
    "trick": [
      "watch the dragon!",
      "roar and roll!"
    ],
    "thrown": [
      "wheeeeee!",
      "draaaagon... fliiiies!"
    ],
    "landed": [
      "rawr. landed.",
      "a dragon never falls. it lands."
    ],
    "error": [
      "grr. that's not right.",
      "a dragon's wrath... small."
    ],
    "dash": [
      "rawr! quick!",
      "scurry scurry!"
    ],
    "snack": [
      "a snack for the dragon?",
      "crunch crunch."
    ],
    "twirl": [
      "dragon spin!",
      "roar and twirl!"
    ],
    "stretch": [
      "big dragon stretch.",
      "wings up!"
    ],
    "sleep": [
      "dragon nap.",
      "curled up. zzz."
    ],
    "dig": [
      "buried treasure hunt!",
      "rawr dig rawr!"
    ]
  },
  "slime": {
    "hello": [
      "bloop! hi!",
      "oh! hello hello!"
    ],
    "idle": [
      "bloop bloop.",
      "i'm squishy and i know it.",
      "being a slime is so comfy.",
      "blorp? blorb.",
      "look, i jiggled."
    ],
    "petted": [
      "jiggle jiggle, nice.",
      "aww, squish!",
      "bloop! again!"
    ],
    "trick": [
      "watch me wobble!",
      "bloop, bloop, ta-da!"
    ],
    "thrown": [
      "wheeeee bloop!",
      "boing!"
    ],
    "landed": [
      "squish. i'm fine.",
      "bloop. bounced."
    ],
    "error": [
      "splorch. no good.",
      "i'm a puddle of sad."
    ],
    "dance": [
      "bloop dance!",
      "jiggle jiggle jiggle!"
    ],
    "stretch": [
      "streeeeetch squish.",
      "bloop... bloop..."
    ],
    "snack": [
      "slurp! snack!",
      "gulp. tasty."
    ],
    "sleep": [
      "sleepy slime...",
      "bloop... zzz..."
    ],
    "twirl": [
      "spin bloop spin!",
      "wheee jiggle!"
    ],
    "play": [
      "play time bloop!",
      "catch me, squish!"
    ]
  },
  "pocket-drone": {
    "hello": [
      "ping! hello.",
      "drone reporting in."
    ],
    "idle": [
      "hovering at optimal height.",
      "camera off. i promise.",
      "rotor check complete.",
      "scanning for anything interesting.",
      "battery steady. mood steady."
    ],
    "petted": [
      "contact noticed. pleasant.",
      "pat received. thanks.",
      "that's not in my manual, but i like it."
    ],
    "trick": [
      "flight routine alpha!",
      "watch the rotors!"
    ],
    "thrown": [
      "whoa, flight mode!",
      "unplanned takeoff!"
    ],
    "landed": [
      "touchdown. flawless.",
      "landing gear... i don't have gear."
    ],
    "error": [
      "buzz. system fault.",
      "rotor wobble. not good."
    ],
    "look": [
      "scanning sector.",
      "targets acquired: zero."
    ],
    "twirl": [
      "rotor spin, rotate!",
      "loop de loop!"
    ],
    "dash": [
      "zoom mode!",
      "hitting top speed!"
    ],
    "dance": [
      "drone dance protocol.",
      "hover and groove."
    ],
    "sing": [
      "beep bzzz beep.",
      "a little signal song."
    ]
  },
  "frog": {
    "hello": [
      "ribbit! hi!",
      "oh hey, ribbit."
    ],
    "idle": [
      "ribbit ribbit.",
      "nice spot on the rail.",
      "waiting for flies. any minute now.",
      "i jumped once. it was great.",
      "ribbit is a full sentence."
    ],
    "petted": [
      "aw, ribbit.",
      "pat pat. nice.",
      "that's the spot, ribbit."
    ],
    "trick": [
      "big jump!",
      "watch me ribbit!"
    ],
    "thrown": [
      "ribbit! wheee!",
      "jump jump!"
    ],
    "landed": [
      "ribbit. good land.",
      "sticky feet!"
    ],
    "error": [
      "ribbit. no good.",
      "croaked the wrong way."
    ],
    "snack": [
      "fly? fly!",
      "ribbit, snack time!"
    ],
    "sing": [
      "ribbit ribbit ribbit~",
      "croak croak!"
    ],
    "dig": [
      "digging a cool spot.",
      "ribbit, dirt!"
    ],
    "dance": [
      "frog dance!",
      "hop hop, ribbit!"
    ],
    "stretch": [
      "big frog stretch.",
      "ribbit, reach!"
    ]
  },
  "mushroom": {
    "hello": [
      "oh, hello.",
      "hi. i'm a mushroom."
    ],
    "idle": [
      "i'm mostly roots and chill.",
      "the soil under the rail is nice.",
      "do i smell like rain? good.",
      "a quiet day under the cap.",
      "spores are fine. i'm fine."
    ],
    "petted": [
      "oh! gentle pat.",
      "that's lovely.",
      "my cap likes that."
    ],
    "trick": [
      "watch the cap wobble!",
      "ta-da! mushroom style!"
    ],
    "thrown": [
      "whoa, whoa, spores!",
      "not a flying mushroom!"
    ],
    "landed": [
      "plop. cap intact.",
      "spores everywhere. worth it."
    ],
    "error": [
      "oh no. a bruise on my cap.",
      "that spore was a bad sign."
    ],
    "rest": [
      "resting under my cap.",
      "rooted. in a good way."
    ],
    "sleep": [
      "mushroom nap...",
      "spores drifting... zzz."
    ],
    "peek": [
      "peeking under the cap.",
      "hello from down here."
    ],
    "dance": [
      "cap wobble dance!",
      "wiggle wiggle wiggle."
    ],
    "stretch": [
      "a tall stretch for a mushroom.",
      "reaching for the light."
    ],
    "sing": [
      "hum hum hum.",
      "a quiet mushroom song."
    ]
  },
  "ghost-bat": {
    "hello": [
      "eek! hi!",
      "oh! hello!"
    ],
    "idle": [
      "screee! ...sorry.",
      "hanging in there. literally.",
      "i flap, therefore i am.",
      "did something move? i moved.",
      "tiny wings, big day."
    ],
    "petted": [
      "eek! nice.",
      "pat pat, flutter.",
      "that's lovely."
    ],
    "trick": [
      "watch the wings!",
      "upside-down trick!"
    ],
    "thrown": [
      "whooooa!",
      "wheee flap flap!"
    ],
    "landed": [
      "oof. wings up.",
      "landed! mostly."
    ],
    "error": [
      "eek! something's wrong.",
      "flap flap, panic."
    ],
    "dash": [
      "zoomzoomzoom!",
      "screee!"
    ],
    "twirl": [
      "bat spin!",
      "flap and twirl!"
    ],
    "peek": [
      "peeking from the shadows.",
      "boo? no, just bat."
    ],
    "look": [
      "watching the dark.",
      "ears up. listening."
    ],
    "sleep": [
      "hanging nap...",
      "dreaming of bugs."
    ],
    "sing": [
      "eek eek eeeek~",
      "a tiny bat song."
    ]
  },
  "turtle": {
    "hello": [
      "oh. hello there.",
      "hi. slow day?"
    ],
    "idle": [
      "no need to hurry.",
      "the shell is cozy today.",
      "took me an hour to get here. worth it.",
      "slow and steady is my whole thing.",
      "i'm thinking. give me a minute."
    ],
    "petted": [
      "oh, that's nice.",
      "head out, happy heart.",
      "thank you, kind hand."
    ],
    "trick": [
      "watch the shell roll!",
      "ta-da... slowly."
    ],
    "thrown": [
      "whoa! too fast!",
      "turtles aren't meant to fly!"
    ],
    "landed": [
      "thud. shell held.",
      "right way up. good."
    ],
    "error": [
      "oh dear. that's not good.",
      "turtles don't rush into trouble."
    ],
    "rest": [
      "just resting in my shell.",
      "a slow breath."
    ],
    "sleep": [
      "long turtle nap...",
      "zzz... slow zzz..."
    ],
    "snack": [
      "lettuce? a leaf?",
      "slow nibble."
    ],
    "peek": [
      "head out. all clear.",
      "peeking from the shell."
    ],
    "stretch": [
      "neck stretch. nice.",
      "big slow stretch."
    ]
  },
  "star": {
    "hello": [
      "hi! twinkle twinkle!",
      "oh! hello hello!"
    ],
    "idle": [
      "i'm made of shine.",
      "do you like my glow? i like my glow.",
      "spinning is my favorite.",
      "wish on me. i'm listening.",
      "twinkle twinkle, little me."
    ],
    "petted": [
      "eek! shiny happy!",
      "that's nice. twinkle!",
      "pat the star!"
    ],
    "trick": [
      "spin spin spin!",
      "twinkle trick!"
    ],
    "thrown": [
      "wheee! a shooting star!",
      "twinkle up up up!"
    ],
    "landed": [
      "twinkle landing!",
      "sparkle. landed."
    ],
    "error": [
      "oh no. i dimmed a little.",
      "twinkle... off."
    ],
    "twirl": [
      "twirl twirl twirl!",
      "spin, shine, spin!"
    ],
    "sing": [
      "la la la twinkle~",
      "a star song!"
    ],
    "dance": [
      "star dance!",
      "twinkle two-step!"
    ],
    "sleep": [
      "sleeping star...",
      "dimmed for cozy..."
    ],
    "peek": [
      "peeking with a twinkle.",
      "shh, i'm hiding badly."
    ]
  }
}

/** Lines any companion can fall back on when it has nothing of its own for a moment. */
export const SHARED: PetLines = {
  "hello": [
    "oh, hi.",
    "you're back."
  ],
  "idle": [
    "just taking it easy.",
    "nice day on the rail.",
    "hello from down here.",
    "nothing to report. yet."
  ],
  "petted": [
    "that's the spot.",
    "again, please.",
    "i needed that."
  ],
  "trick": [
    "watch this!",
    "ta-da!",
    "no hands!"
  ],
  "thrown": [
    "wheee!",
    "not again!"
  ],
  "landed": [
    "oof.",
    "i meant to do that."
  ],
  "error": [
    "oh no.",
    "that did not go to plan."
  ],
  "walk": [
    "a little stroll.",
    "off I go.",
    "wandering along."
  ],
  "dash": [
    "zoom!",
    "quick quick!",
    "watch me go!"
  ],
  "look": [
    "hmm, what's over there?",
    "looking around.",
    "nothing yet."
  ],
  "snack": [
    "a tiny snack.",
    "mm, tasty.",
    "snack break."
  ],
  "groom": [
    "a quick tidy-up.",
    "gotta look sharp."
  ],
  "stretch": [
    "big stretch.",
    "ooh, that's better."
  ],
  "rest": [
    "just resting.",
    "taking a breather."
  ],
  "perch": [
    "nice view from here.",
    "perched and comfy."
  ],
  "sleep": [
    "zzz...",
    "a little nap..."
  ],
  "dance": [
    "dance break!",
    "watch these moves."
  ],
  "sing": [
    "la la la~",
    "a little tune."
  ],
  "dig": [
    "digging in.",
    "what's under here?"
  ],
  "peek": [
    "peekaboo.",
    "just peeking."
  ],
  "twirl": [
    "spin!",
    "round and round."
  ],
  "follow": [
    "i'll tag along.",
    "wait for me!"
  ],
  "wave": [
    "hi there!",
    "hey, friend!"
  ],
  "chat": [
    "hi! nice to see you.",
    "how's the rail today?",
    "lovely weather down here."
  ],
  "play": [
    "let's play!",
    "catch me if you can!",
    "tag, you're it!"
  ],
  "cuddle": [
    "aww, cozy.",
    "snuggle time.",
    "stay close."
  ],
  "startle": [
    "eek!",
    "whoa!",
    "didn't see that coming."
  ]
}

/** Key for one line of a pet's own pool. */
export function petSayKey(id: PetID, moment: PetMoment, index: number) {
  return `ambience.pets.say.${id}.${moment}.${index}`
}

/** Key for one shared fallback line. */
export function sharedSayKey(moment: PetMoment, index: number) {
  return `ambience.pets.say.all.${moment}.${index}`
}

/**
 * The pool to draw from for one pet and moment. When the pet has lines of its own for that moment they are used
 * exclusively, so a cat's snack lines and a frog's snack lines never mix.
 */
export function linesFor(id: PetID, moment: PetMoment): readonly string[] {
  const own = VOICES[id]?.[moment]
  const pool = own && own.length > 0 ? own : SHARED[moment] ?? SHARED.idle ?? []
  const prefix = own && own.length > 0 ? id : "all"

  return pool.map((_, index) => `ambience.pets.say.${prefix}.${moment}.${index}`)
}
