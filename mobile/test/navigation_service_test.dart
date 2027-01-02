import 'package:flutter_test/flutter_test.dart';
import 'package:rutiva/data/models.dart';
import 'package:rutiva/services/navigation_service.dart';
import 'package:rutiva/ui/widgets.dart';

void main() {
  group('NavigationService', () {
    test('builds geo URI with coords and label', () {
      final uri = NavigationService.buildGeoUri(
        lat: 10.399,
        lng: -71.436,
        label: 'Abasto La Esquina',
      );
      expect(
        uri,
        'geo:10.399000,-71.436000?q=10.399000,-71.436000(Abasto%20La%20Esquina)',
      );
    });

    test('builds geo URI with label only when coords are missing', () {
      final uri = NavigationService.buildGeoUri(label: 'Ferretería Central');
      expect(uri, 'geo:0,0?q=Ferreter%C3%ADa%20Central');
    });

    test('builds Google Maps fallback URL with coords', () {
      final url = NavigationService.buildMapsFallbackUrl(
        lat: 10.399,
        lng: -71.436,
      );
      expect(
        url,
        'https://www.google.com/maps/dir/?api=1&destination=10.399000,-71.436000',
      );
    });

    test('returns null when neither coords nor label are provided', () {
      expect(NavigationService.buildGeoUri(), isNull);
      expect(NavigationService.buildMapsFallbackUrl(), isNull);
    });
  });

  group('Manifest handling_tag & destination parsing', () {
    test('parses handling_tag and destination fields from manifest JSON', () {
      final item = ManifestItem.fromJson({
        'route_detail_id': 'd1',
        'status': 'IN_TRUCK',
        'assigned_quantity': 2,
        'delivered_quantity': 0,
        'return_required': false,
        'destination_label': 'Ferretería El Clavo',
        'destination_lat': 10.399,
        'destination_lng': -71.436,
        'product': {
          'id': 'p1',
          'barcode_qr': 'QR-123',
          'description': 'Frascos de vidrio x12',
          'unit': 'BOX',
          'weight': 8.5,
          'handling_tag': 'FRAGILE',
        },
      });

      expect(item.product.handlingTag, 'FRAGILE');
      expect(item.destinationLabel, 'Ferretería El Clavo');
      expect(item.destinationLat, 10.399);
      expect(item.destinationLng, -71.436);
      expect(item.hasDestination, isTrue);
      expect(HandlingTagBanner.metaFor(item.product.handlingTag)?.shortLabel,
          'FRÁGIL');
    });
  });
}
