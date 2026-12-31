"""Run with python -m unittest discover -s tools -p test_request_routes.py."""
import unittest

import check_request_routes as check


class RequestRoutes(unittest.TestCase):
    def test_import_and_guard_are_not_dispatch(self):
        body = """
        use silkroad_protocol::example::Ignored;
        if packet.opcode() == Ignored::ID { return Err(packet); }
        handle_packets!(packet, cmd, entity, [other::Handled, Simple]);
        friend!(FriendAnswer, Answer);
        packet.into_packet::<movement::StopMovement>()?;
        """
        self.assertEqual(check.dispatch_types(body), {"Handled", "Simple", "FriendAnswer", "StopMovement"})

    def test_only_the_registered_direction_counts(self):
        types = {1: {"Answer", "Question"}, 2: {"Other"}, 3: {"OK"}}
        self.assertEqual(
            check.audit({1, 2, 3}, types, {"Question", "OK"}, {"Answer", "Other", "OK"}),
            ({2}, {1}),
        )

    def test_reference_routes(self):
        ids = {int(token, 16) for token in check.FIXTURE.read_text().split()}
        self.assertEqual(len(ids), 215)
        registered, routed = check.registrations(), check.routes()
        for name in ("AcademyApply", "ExchangeInvite", "StallBuy", "ConsignmentBuy", "FriendAnswer"):
            self.assertIn(name, registered & routed)
        missing, gaps = check.audit(ids, check.packet_types(), registered, routed)
        self.assertFalse(missing - check.UNDECODED)
        self.assertFalse(gaps - check.PENDING)


if __name__ == "__main__":
    unittest.main()
