# The chapter 9 proofs

The README names the seventy-three harnesses. These fourteen are about chapter 9 of the Universal
Serial Bus (USB) 2.0 specification. Twelve are in `src/verification.rs`, with the thirteen class
harnesses that the [class module page](class-module-proofs.md) lists: five for the boot keyboard
and eight for the hub.

The other two are in `src/device_state.rs`. Each holds for every input up to the bound it names.

Nine are about chapter 9's descriptors, binary object store (BOS) and status replies:

- `the_header_parsers_are_total`: for every byte string of up to 20 bytes, the device descriptor,
  configuration header, interface descriptor and endpoint descriptor parsers and
  `control_packet_size_code` never panic.
- `the_descriptor_walk_is_total_and_yields_whole_descriptors`: for every configuration of up to 25
  bytes, `Descriptors` never panics. Every descriptor it yields lies inside the buffer and
  `wTotalLength`, starts where the last one ended and carries its own length. A walk begins only
  over a buffer that holds all of `wTotalLength`, and one that ends without a refusal ends exactly
  there.
- `the_configuration_walk_is_total_and_pairs_each_endpoint_with_its_interface`: for every
  configuration of up to 25 bytes, `ConfigurationWalk` never panics, yields an endpoint descriptor
  as an endpoint exactly when an interface came before it, and pairs it with the last interface it
  yielded.
- `two_interfaces_pair_their_own_endpoints`: a fixed 41-byte shape holds two interfaces with an
  endpoint after each, cut at every length. The walk pairs each endpoint with its own interface.
- `the_device_descriptor_parser_is_total_and_reads_each_field_from_its_byte`: for every byte
  string of up to 20 bytes, `DeviceDescriptor::parse` never panics, accepts only a whole device
  descriptor, and reads each field from the byte USB 2.0 Table 9-8 gives it.
- `the_interface_association_parser_is_total_and_reads_each_field_from_its_byte`: for every
  byte string of up to eight bytes, the interface association parser never panics, accepts only a
  whole association, and reads each field from its byte.
- `the_superspeed_companion_parser_is_total_and_reads_each_field_from_its_byte`: for every byte
  string of up to six bytes, the `SuperSpeed` companion parser never panics, accepts only a whole
  companion, and reads each field from its byte.
- `the_bos_parser_and_capability_walk_are_total_and_yield_whole_capabilities`: for every byte
  string of up to 25 bytes, the BOS parser and its capability walk never panic. Every capability
  yielded is whole and inside `wTotalLength`, and a walk that ends quietly ends exactly there. The
  walk reads a USB 2.0 extension and a `SuperSpeed` capability as themselves exactly when they
  hold their layout, each field from its own byte.
- `the_standard_status_parsers_are_total_and_read_only_defined_bits`: for replies of up to
  three bytes, neither status parser panics or takes a reserved bit.

Three are about enumeration. Each drives the plan at any speed, any address from 1 to 127, any
chosen configuration index, with or without strings, through up to nine steps, each answered by up
to 20 bytes the solver chooses:

- `the_enumeration_step_is_total`: building each transfer and taking each reply never panic, and
  the plan ends within nine steps. The configuration header and configuration steps carry the
  chosen index, and a continuing plan keeps it.
- `no_request_reaches_a_nonzero_bus_address_before_it_is_assigned`: every transfer before
  `SET_ADDRESS` goes to address 0, `SET_ADDRESS` carries the plan's address and is issued once,
  and every transfer after it goes to that address.
- `a_host_controller_bus_address_step_is_taken_only_in_place_of_set_bus_address`: a host controller's
  report of its own address step moves the plan on only where `SET_ADDRESS` stands, for any
  address from 1 to 127, and every transfer after it goes to the address the controller
  reported.

Two are about the device states of chapter 9, and need no bound, since every state and event is
in the proof:

- `the_transition_is_total_and_refuses_what_chapter_9_refuses`: for every state and event,
  `DeviceState::transition` never panics. It accepts a request only in default, address or
  configured, and refuses `SET_ADDRESS` above 127 or to a configured device and
  `SET_CONFIGURATION` to a device in default. A power loss ends in attached, a reset in default,
  and a resume in the state the suspend left.
- `configured_is_entered_only_when_addressed`: one event moves a device into configured, awake or
  suspended, only from address, and a device starts in attached. By induction, no sequence of
  events of any length reaches configured without passing through address.

## What lies outside the proofs

A few things lie outside the proofs. A configuration longer than 25 bytes in any shape but the
fixed one is what a real composite device sends; unit tests and a fuzz target reach those. The
grouping function, `interfaces_in_association`, has unit and fixture tests and no harness of its
own: it is a filter over the proven walk, not a parser. The converse of the report proof, that
every key which changed produces an event, has tests and no proof.
