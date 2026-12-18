import type { Lead } from '../api/save-editor'

/** Who each mission is played as, where only one lead can play it, by title with everything but letters and digits
 *  dropped. Missions either lead can play are left out: the player keeps whoever they are. */
export const MISSION_LEADS: Readonly<Record<string, Lead>> = {
  adventuresinbabysitting: 'jason', // Adventures in Babysitting
  amateurhour: 'lucia', // Amateur Hour
  ambulancechaser: 'lucia', // Ambulance Chaser
  anotherlife: 'lucia', // Another Life
  behindonpayments: 'lucia', // Behind on Payments
  bloodsweatandgear: 'lucia', // Blood Sweat and Gear
  boobietime: 'jason', // Boobie Time
  breakfastrun: 'lucia', // Breakfast Run
  buckme: 'jason', // Buck Me
  buildingalife: 'jason', // Building a Life
  buyflowers: 'jason', // Buy Flowers
  buyluciaanecklace: 'jason', // Buy Lucia a Necklace
  carservice: 'lucia', // Car Service
  cashinjections: 'lucia', // Cash Injections
  catchabiggerfish: 'jason', // Catch a Bigger Fish
  cleanupafterdonnie: 'jason', // Clean Up After Donnie
  clearskies: 'jason', // Clear Skies
  clockout: 'jason', // Clock Out
  closesurveillance: 'jason', // Close Surveillance
  cominghome: 'jason', // Coming Home
  cooties: 'lucia', // Cooties
  dailydriver: 'lucia', // Daily Driver
  dealerschoice: 'jason', // Dealer's Choice
  deliverymethod: 'jason', // Delivery Method
  depositcashintobuckme: 'jason', // Deposit Cash Into BuckMe
  dongone: 'jason', // Don Gone
  donnieslostdrugs: 'jason', // Donnie's Lost Drugs
  downtoearth: 'jason', // Down to Earth
  fengshui: 'jason', // Feng Shui
  findthelostdrugs: 'jason', // Find the Lost Drugs
  freshevidence: 'jason', // Fresh Evidence
  gearup: 'jason', // Gear Up
  getluciasclothes: 'jason', // Get Lucia's Clothes
  getshirleysrum: 'jason', // Get Shirley's Rum
  getthechop: 'jason', // Get The Chop
  girlstrip: 'lucia', // Girls' Trip
  gonefishing: 'jason', // Gone Fishing
  gotpillspainkillersupplier: 'lucia', // Got Pills? Painkiller Supplier
  herekittykitty: 'jason', // Here, Kitty Kitty
  heyarnold: 'jason', // Hey Arnold!
  homesweethome: 'lucia', // Home Sweet Home
  howdoilook: 'lucia', // How Do I Look?
  islanddreams: 'jason', // Island Dreams
  justascratch: 'jason', // Just a Scratch
  justmovedin: 'lucia', // Just Moved In
  labfees: 'jason', // Lab Fees
  makinggainz: 'lucia', // Making Gainz
  mamiknowsbest: 'lucia', // Mami Knows Best
  meditatewithlucia: 'jason', // Meditate with Lucia
  moses: 'lucia', // Moses
  newlook: 'lucia', // New Look
  overnightcharges: 'lucia', // Overnight Charges
  pickupagun: 'lucia', // Pick Up a Gun
  pickupgroceries: 'jason', // Pick Up Groceries
  pickupshayna: 'lucia', // Pick Up Shayna
  pipework: 'jason', // Pipework
  playnurse: 'lucia', // Play Nurse
  raceagainstyago: 'jason', // Race Against Yago
  recalibration: 'jason', // Recalibration
  rideordie: 'jason', // Ride or Die
  ringthebell: 'jason', // Ring the Bell!
  saveforthefuture: 'jason', // Save for the Future
  slamdunk: 'lucia', // Slam Dunk
  southleonidarealestate: 'lucia', // South Leonida Real Estate
  stealthescooter: 'jason', // Steal the Scooter
  swamped: 'jason', // Swamped
  teambuilding: 'lucia', // Team Building
  toomuchbaggage: 'jason', // Too Much Baggage
  tyrone: 'jason', // Tyrone
  unwantedattention: 'jason', // Unwanted Attention
  watchit: 'jason', // Watch It
  whatsinthebag: 'lucia', // What's in the Bag?
}

export const leadKey = (title: string) => title.toLowerCase().replace(/[^a-z0-9]/g, '')
