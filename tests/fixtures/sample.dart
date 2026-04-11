import 'package:flutter/material.dart';
import 'dart:async';

/// A simple stateless widget demonstrating class inheritance.
class MyWidget extends StatelessWidget {
  void build(BuildContext context) {}

  String getName() {
    return "MyWidget";
  }
}

/// A service class with no superclass.
class UserService {
  String fetchUser(String id) {
    return id;
  }

  void deleteUser(String id) {}
}

/// Top-level helper function.
void main() {
  runApp(MyWidget());
}

String formatName(String first, String last) {
  return '$first $last';
}
